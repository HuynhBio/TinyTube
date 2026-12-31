# Nhật ký thay đổi (Changelog)

**Tiếng Việt** · [English](CHANGELOG.en.md)

Tất cả các thay đổi đáng chú ý của **TinyTube** được ghi nhận tại đây theo chuẩn [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) và [Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-31

### Thêm mới (Added)
- **Phát hành đầu tiên của TinyTube** — ứng dụng YouTube gốc (native) siêu nhẹ, không quảng cáo cho Windows và Linux, tách nhánh phát triển từ **Stream Tube Desktop v1.0.7**, xây dựng bằng Rust, GPUI và `libmpv`.
- **Nhận diện & Ngôn ngữ**:
  - Thiết kế lại logo hình học TinyTube và bộ biểu tượng ứng dụng theo màu nhấn.
  - Đặt **Tiếng Việt (`vi`)** làm ngôn ngữ mặc định cho giao diện, YouTube và phụ đề (hỗ trợ đồng bộ 16 ngôn ngữ).
  - Viết lại tài liệu [README.md](README.md) (Tiếng Việt chính) và [README.en.md](README.en.md) (Tiếng Anh phụ) kèm ảnh chụp đủ 5 phong cách giao diện (*Obsidian*, *Cinema*, *Bento*, *Tiling*, *Editorial*) cùng hướng dẫn biên dịch bằng script và thủ công hoàn toàn.
- **Hiệu năng & Dựng hình**:
  - Dựng video zero-copy qua DXGI/D3D11 shared texture trên Windows kèm dự phòng phần mềm tự động (`"sw"`).
  - Cô lập dựng hình `VideoSurface` và `AmbientGlow` (luồng UI 0 Hz khi xem video đã ẩn thanh điều khiển).
  - Khởi động tức thì với ảnh chụp trang chủ ngay khung hình đầu tiên và bộ nhớ đệm ảnh thu nhỏ LRU 64 MiB trên ổ đĩa (tự tắt trong chế độ Ẩn danh).
  - Tăng tốc mở video nhờ khởi tạo sẵn engine/TLS, tải trước song song cho cả luồng live và VOD HLS/DASH, cơ chế dự phòng đa client song song và proxy cục bộ HTTP/1.1 Keep-Alive.
- **Tính năng phát & Desktop**:
  - Phát không quảng cáo đến 4K, SponsorBlock, DeArrow, Return YouTube Dislike, PiP & Mini-player tự động khi cuộn, tab đa cửa sổ, 5 phong cách giao diện & chủ đề tùy biến, tìm kiếm bằng giọng nói trên máy (TinyASR), dịch phụ đề song ngữ theo thời gian thực, nhận diện nhạc Shazam v2, thư viện xem offline và userscript mở nhanh từ trình duyệt (`tinytube://`).
  - Hỗ trợ chặn tắt màn hình khi xem video trên Linux XWayland qua fallback D-Bus không chặn UI (`org.freedesktop.ScreenSaver` → `org.freedesktop.portal.Inhibit`) khi X11 `MIT-SCREEN-SAVER` không khả dụng.
- **Biên dịch, Đóng gói & Tối ưu dung lượng**:
  - Thêm script kiểm tra phụ thuộc, biên dịch và đóng gói `.7z` tự động cho Windows (`tools/build-windows.ps1`) và Linux (`tools/build-linux.sh`).
  - Tách riêng Cargo profile `[profile.release-min]` kèm hỗ trợ biên dịch `std` tối giản (`-Z build-std`) bằng Rust nightly khóa cứng ngày trong `tools/rust-nightly-toolchain.txt` (`nightly-2026-12-29`), luôn chỉ định rõ `--target` và `--locked`.

### Thay đổi (Changed)
- **Giấy phép**: Chuyển giấy phép dự án sang **GNU General Public License v3.0 trở lên (`GPL-3.0-or-later`)** đồng thời giữ nguyên đầy đủ thông báo bản quyền MIT gốc (`assets/licenses/UPSTREAM-MIT-LICENSE.txt` và `assets/licenses/THIRD_PARTY_LICENSES.md`).
- **Giảm dung lượng file thực thi Linux**:
  - Khử trùng lặp 2 phiên bản `zbus` trong cây phụ thuộc bằng cách ghim `notify-rust <4.19` dùng chung `zbus 5`.
  - Chuyển `ureq` trên Linux sang OpenSSL hệ thống (`native-tls-no-default`) thay vì nhúng `rustls`, `ring` và `webpki-roots`.
  - Cắt bỏ các backend không dùng (`metal`, `webgpu`) khỏi `wgpu` trên Linux (giữ nguyên Vulkan và OpenGL ES).
  - Liên kết động `libsqlite3` hệ thống trên Linux thay vì nhúng tĩnh SQLite.
- **Định dạng phân phối**: Thống nhất cung cấp bản phát hành dạng nén `.7z` cho cả Windows và Linux.

### Sửa lỗi (Fixed)
- **Mất tiếng khi xem trực tiếp & tải video chậm**: Loại bỏ cờ FFmpeg `reconnect_streamed=1` gây lặp phân đoạn HLS chunked dẫn đến tràn hàng đợi và mất âm thanh; bổ sung chặn HTTP `416`, tải trước phân đoạn mở đầu live HLS và cache master playlist trực tiếp.
- **Không mở cửa sổ trên Linux**: Bật feature `wayland` và `x11` trên `gpui-platform` để bản build Linux mở cửa sổ đồ họa thay vì chạy chế độ headless.
- **GitHub Actions Linux CI**: Chuyển runner sang `ubuntu-24.04`, bổ sung `libasound2-dev`, `libsqlite3-dev` và dùng `meson` từ `apt`.

### Bảo mật & Quyền riêng tư (Security)
- **Xóa sạch dữ liệu khi đăng xuất**: Khi đăng xuất tài khoản Google, ứng dụng xóa toàn bộ token tài khoản, danh sách kênh đăng ký đồng bộ, lịch sử xem và bộ nhớ đệm liên quan.
