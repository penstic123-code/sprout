// 视口：世界坐标 ↔ 屏幕坐标（CSS 像素）。滚轮以鼠标为中心缩放，拖动平移。

export class Camera {
  x = 0;
  y = 0;
  zoom = 1;
  w = 1;
  h = 1;

  toScreen(wx, wy) {
    return [(wx - this.x) * this.zoom + this.w / 2, (wy - this.y) * this.zoom + this.h / 2];
  }

  toWorld(sx, sy) {
    return [(sx - this.w / 2) / this.zoom + this.x, (sy - this.h / 2) / this.zoom + this.y];
  }

  // 鼠标下的世界点缩放前后不动。
  zoomAt(sx, sy, factor, view) {
    const [wx, wy] = this.toWorld(sx, sy);
    this.zoom = Math.min(view.zoom_max, Math.max(view.zoom_min, this.zoom * factor));
    this.x = wx - (sx - this.w / 2) / this.zoom;
    this.y = wy - (sy - this.h / 2) / this.zoom;
  }

  pan(dx, dy) {
    this.x -= dx / this.zoom;
    this.y -= dy / this.zoom;
  }

  // right：右边被面板挡住的宽度，不算在可用区域里。
  fit([x0, y0, x1, y1], margin = 60, right = 0) {
    this.zoom = Math.min((this.w - right - margin * 2) / (x1 - x0), (this.h - margin * 2) / (y1 - y0));
    this.x = (x0 + x1) / 2 + right / 2 / this.zoom;
    this.y = (y0 + y1) / 2;
  }
}
