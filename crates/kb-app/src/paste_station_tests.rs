//! 在独立进程的非交互 Windows 窗口站内验证图片复制，不触碰用户桌面剪贴板。

use super::*;

#[test]
#[ignore = "requires a dedicated process and a private Windows window station"]
fn private_station_image_roundtrip() {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, sa: *const c_void) -> *mut c_void;
        fn SetProcessWindowStation(station: *mut c_void) -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn CountClipboardFormats() -> i32;
    }
    // SAFETY: 使用系统分配的非交互窗口站，专用测试进程退出时释放。
    unsafe {
        let station = CreateWindowStationW(std::ptr::null(), 0, 0x02000000, std::ptr::null());
        assert!(!station.is_null());
        assert_ne!(SetProcessWindowStation(station), 0);
    }
    std::thread::spawn(|| {
        // SAFETY: 只查询格式数，不覆盖已有数据。
        if unsafe { CountClipboardFormats() } != 0 {
            // 同一登录会话的非交互窗口站可能保留上次测试的标记。
            assert_eq!(read_text().as_deref(), Some("updated"));
        }
        let mut writer = ImageWriter::default();
        let stamp = ImageStamp::default();
        let img = image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]));
        assert!(writer.write_image(pixels(img.clone()), &stamp, ImageIntent::begin()).unwrap());
        assert!(same_photo(&stamp));
        assert!(holds_media() && holds_files());
        // SAFETY: CF_DIBV5 = 17，只查询系统格式是否可用。
        assert_ne!(unsafe { IsClipboardFormatAvailable(17) }, 0);
        let mut other = arboard::Clipboard::new().unwrap();
        let read = other.get_image().unwrap();
        assert_eq!((read.width, read.height), (3, 2));
        assert_eq!(read.bytes.as_ref(), img.as_raw().as_slice());
        let before = ImageIntent::begin();
        other.set_text("updated").unwrap();
        assert!(!same_photo(&stamp));
        assert!(writer.write_image(pixels(img), &stamp, before).is_err());
        assert_eq!(other.get_text().unwrap(), "updated");
        assert!(!holds_media() && !holds_files());
        let copied = sequence();
        assert!(matches_text("updated", copied));
        assert!(matches_text("", copied), "刚复制的空白卡片也可以在白板粘贴");
        other.set_text("updated").unwrap();
        assert!(!matches_text("updated", copied), "其他软件复制同一段文字后，不能再粘回上一张整卡");
        assert!(!matches_text("", copied));
        // 连按两次复制时，命令线程可能还没来得及写入第一张。
        let first = ImageIntent::begin();
        let delayed_crop = ImageIntent::begin();
        let second = ImageIntent::begin();
        let a = ImageStamp::default();
        let b = ImageStamp::default();
        let make = |w| pixels(image::RgbaImage::from_pixel(w, 2, image::Rgba([10, 20, 30, 255])));
        assert!(writer.write_image(make(2), &a, first).unwrap());
        let result = writer.write_image(make(4), &b, second);
        let stale = writer.write_image(make(8), &ImageStamp::default(), delayed_crop);
        let width = other.get_image().unwrap().width;
        let winner = (!same_photo(&a), same_photo(&b));
        other.clear().unwrap();
        assert!(result.expect("第二次复制应覆盖第一次"));
        assert!(!stale.expect("先请求的裁图晚到时应跳过"));
        assert_eq!((width, winner), (4, (true, true)));
    }).join().unwrap();
}
