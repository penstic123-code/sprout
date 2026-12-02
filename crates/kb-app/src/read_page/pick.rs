//! 「选中即摘」的那一次摘录：发出去时带一个标签，回信按标签认；认过（或失败的回信）就丢。
//! 只认带这个标签的回信，所以没回来的、失败的摘录不会让后来的普通摘录也说成「已摘」。

#[derive(Default)]
pub(super) struct PickTag(Option<u64>);

impl PickTag {
    /// 这次摘录是选中即摘摘的，回信带 tag。
    pub fn set(&mut self, tag: u64) {
        self.0 = Some(tag);
    }

    /// 摘录的回信（成败都算）到了：它是不是那一次。
    pub fn take(&mut self, tag: u64) -> bool {
        self.0.take_if(|t| *t == tag).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::PickTag;

    /// 失败的选中即摘（回信没有 id，也要走 take）之后，普通摘录（tag 0）不是「已摘」；别的标签也不是。
    #[test]
    fn only_the_tagged_reply_counts_as_picked() {
        let mut p = PickTag::default();
        assert!(!p.take(0));
        p.set(5);
        assert!(!p.take(0));
        assert!(!p.take(6));
        assert!(p.take(5));
        assert!(!p.take(5));
        p.set(7);
        assert!(p.take(7));
        assert!(!p.take(0));
    }
}
