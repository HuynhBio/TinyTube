<p align="center">
  <img src="assets/logo.png" alt="TinyTube" width="110">
</p>

<h1 align="center">TinyTube</h1>

<p align="center">
  Ứng dụng YouTube gốc (native) siêu nhanh, không quảng cáo và tôn trọng quyền riêng tư cho <b>Windows</b> và <b>Linux</b>.<br>
  Xây dựng bằng Rust, <a href="https://www.gpui.rs">GPUI</a> và <a href="https://mpv.io">libmpv</a>.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-0078D6" alt="Windows và Linux">
  <img src="https://img.shields.io/badge/built%20with-Rust-B7410E" alt="Rust">
  <img src="https://img.shields.io/badge/version-0.1.0-5B5FC7" alt="0.1.0">
  <img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="Giấy phép GPL-3.0-or-later">
</p>

<p align="center">
  <b>Tiếng Việt</b> · <a href="README.en.md">English</a>
</p>

<p align="center">
  <img src="docs/screenshots/obsidian.png" alt="TinyTube — Giao diện Obsidian" width="880">
</p>

---

## Mục lục

- [5 phong cách giao diện](#5-phong-cách-giao-diện)
- [Tính năng nổi bật](#tính-năng-nổi-bật)
- [Hướng dẫn cài đặt](#hướng-dẫn-cài-đặt)
  - [Windows](#windows)
  - [Linux](#linux)
  - [Chế độ di động (Portable)](#chế-độ-di-động-portable)
  - [Tiện ích mở nhanh từ trình duyệt (Userscript)](#tiện-ích-mở-nhanh-từ-trình-duyệt-userscript)
- [Hướng dẫn sử dụng](#hướng-dẫn-sử-dụng)
  - [Đăng nhập, chế độ cục bộ & quyền riêng tư](#đăng-nhập-chế-độ-cục-bộ--quyền-riêng-tư)
  - [Tab, đa cửa sổ & chế độ Ẩn danh](#tab-đa-cửa-sổ--chế-độ-ẩn-danh)
  - [Tìm kiếm bằng giọng nói ngay trên máy](#tìm-kiếm-bằng-giọng-nói-ngay-trên-máy)
  - [Xem offline & tải xuống video](#xem-offline--tải-xuống-video)
  - [Tùy biến giao diện & chủ đề](#tùy-biến-giao-diện--chủ-đề)
  - [Vị trí lưu dữ liệu & sao lưu](#vị-trí-lưu-dữ-liệu--sao-lưu)
- [Phím tắt mặc định](#phím-tắt-mặc-định)
- [Biên dịch từ mã nguồn](#biên-dịch-từ-mã-nguồn)
- [Giấy phép & Đóng góp](#giấy-phép--đóng-góp)

---

## 5 phong cách giao diện

TinyTube tích hợp sẵn **5 phong cách bố cục độc lập**, chuyển đổi tức thì trong **Cài đặt → Giao diện** mà không cần khởi động lại:

| Phong cách | Mô tả | Hình ảnh minh họa |
| :--- | :--- | :---: |
| **Obsidian** *(Mặc định)* | Tối giản, sắc nét với nền đen xám sâu, lưới 5 cột cân đối và thẻ video không viền. | <img src="docs/screenshots/obsidian.png" alt="Phong cách Obsidian" width="460"> |
| **Cinema** | Tối ưu trải nghiệm rạp phim với nền đen sâu, thanh bên thu gọn dạng biểu tượng và thumbnail lớn 4 cột. | <img src="docs/screenshots/cinema.png" alt="Phong cách Cinema" width="460"> |
| **Bento** | Bố cục thẻ nổi bo góc hiện đại, tách biệt rõ ràng giữa thanh bên và khung nội dung. | <img src="docs/screenshots/bento.png" alt="Phong cách Bento" width="460"> |
| **Tiling** | Mật độ thông tin cao với lưới 6 cột, kèm thanh trạng thái dưới đáy hiển thị trạng thái mạng, dung lượng offline và phím tắt nhanh. | <img src="docs/screenshots/tiling.png" alt="Phong cách Tiling" width="460"> |
| **Editorial** | Tông nền ấm dịu mắt theo phong cách tạp chí, tối ưu cho việc duyệt và đọc lâu dài. | <img src="docs/screenshots/editorial.png" alt="Phong cách Editorial" width="460"> |

---

## Tính năng nổi bật

### Chặn quảng cáo & Quyền riêng tư
- **Không quảng cáo & không gây xao nhãng**: Chặn hoàn toàn quảng cáo đầu, giữa video và bài đăng tài trợ.
- **Tích hợp sẵn các tiện ích cộng đồng**: **SponsorBlock** (tự bỏ qua đoạn tài trợ/intro/outro), **DeArrow** (tiêu đề và ảnh thu nhỏ chống giật tít), **Return YouTube Dislike** (hiển thị lượt không thích), tự động **gắn nhãn video có dùng AI** và bộ lọc nội dung chi tiết.
- **Quyền riêng tư tuyệt đối**: Hoạt động hoàn toàn không cần tài khoản Google; khi đăng xuất khỏi tài khoản Google, ứng dụng tự động xóa sạch dữ liệu tài khoản, kênh đăng ký đồng bộ, lịch sử và bộ nhớ đệm liên quan.

### Trình phát libmpv & Động cơ phát đa client
- **Chất lượng đến 4K & giải mã phần cứng**: Hỗ trợ tùy chọn ưu tiên codec (`AV1`, `VP9`, `H.264`), tự động dùng **Enhanced bitrate** khi video thực sự có luồng Premium.
- **Lấy nguồn đa client siêu nhanh**: Hỗ trợ các client `Tự động`, `TV`, `visionOS`, `Android VR`, `yt-dlp` với cơ chế tự động dự phòng sang `yt-dlp` kèm **tải trước song song (parallel opening prefetch)** cho cả luồng HLS và Adaptive DASH EDL.
- **Công cụ phát chuyên sâu**: Thanh tiêu đề & tên kênh kiểu YouTube, tùy biến phụ đề, danh sách chương (chapters), tỷ lệ màn hình siêu rộng, xoay video, lặp đoạn A-B, tua từng khung hình, chế độ **Chỉ phát âm thanh / Âm nhạc**, tự nhận diện trình phát bên ngoài đã cài trên máy (VLC, mpv, MPC-HC/BE, PotPlayer, Celluloid, Haruna,...) và **tự động tạm dừng thông minh** khi thu nhỏ hoặc bị cửa sổ khác che khuất (nhận biết chia đôi màn hình và chế độ Âm nhạc trên cả Windows & Linux).

### Hình trong hình (PiP), Mini-player & Đa cửa sổ
- **PiP đa màn hình**: Thay đổi kích thước tự do từ 4 cạnh & 4 góc, luôn mở tại góc dưới phải đúng màn hình đang chứa cửa sổ TinyTube và khôi phục nguyên trạng tab Watch/Shorts khi phóng to.
- **Mini-player tự động khi cuộn**: Khi cuộn xuống đọc bình luận trên trang xem video, trình phát thu nhỏ tự động xuất hiện (mặc định bật, có thể tắt trong Cài đặt).
- **Tab kiểu trình duyệt & đa cửa sổ**: Kéo-thả tách/gộp tab giữa nhiều cửa sổ, giữ đúng thứ tự các tab mở ngầm (chuột giữa hoặc `Ctrl+Click`), **Tab ẩn danh**, mở nhanh liên kết YouTube (`Ctrl+O`), khôi phục phiên làm việc trước khi khởi động và phát độc lập nhiều tab cùng lúc.

### Tìm kiếm bằng giọng nói cục bộ (TinyASR)
- Chuyển giọng nói thành văn bản **hoàn toàn trên máy** (không gửi âm thanh lên máy chủ đám mây) với bộ lọc thông cao 80 Hz, Soft AGC có noise gate và giải mã 2 tầng (`beam = 1` trực tiếp → `beam = 4` toàn câu khi hoàn tất).
- **Tự nhận diện song ngữ** bằng `tinylid` (~4.4 MB), nút chuyển nhanh 1 chạm (`VI` / `EN`,...), **chip gợi ý YouTube** bấm chọn trực tiếp ngay khi đang nói, tự tắt tiếng video khi bật mic và tự giải phóng RAM khi nhàn rỗi.

### Trực tiếp, Công chiếu & Shorts
- **Livestream & Công chiếu**: Luôn mở ngay tại **mép trực tiếp** kèm nút `LIVE` nhảy nhanh về giây mới nhất, chọn chất lượng HLS, khung chat trực tiếp, màn hình chờ công chiếu hiển thị đúng múi giờ máy và **số người đang xem theo thời gian thực** trên thumbnail, trình phát, mini-player và PiP.
- **Shorts**: Trình phát dọc tối ưu kèm nút **Tự lướt (Auto-scroll)** và tùy chọn hiển thị ngày đăng & lượt xem.

### Quản lý kênh đăng ký thông minh
- Hỗ trợ đăng ký cục bộ hoặc đồng bộ tài khoản Google, ghim **Kênh yêu thích**.
- Tự động phân loại thành các tab riêng: **Trực tiếp** (gồm đang công chiếu), **Sắp trực tiếp** (sắp xếp theo thời gian chờ ngắn nhất, lọc sự kiện quá giờ), **Video mới**, **Kênh lâu không đăng** (tính cả Shorts) và **Kênh đã xóa / bị khóa** kèm tính năng hủy đăng ký hàng loạt.

### Dịch miễn phí & Nhận diện nhạc
- **Dịch đa nền tảng miễn phí**: Tích hợp Google Translate & Microsoft/Bing (tự dự phòng) hỗ trợ tùy chỉnh ngôn ngữ nguồn, menu dịch nhanh trên thanh trên cùng (16 ngôn ngữ ứng dụng + *Ngôn ngữ khác*), **dịch phụ đề theo thời gian thực** (có chế độ song ngữ), dịch **Live chat**, **bình luận**, **mô tả video** và **văn bản bôi đen**.
- **Nhận diện nhạc không cần API key**: Hiển thị thẻ *Nhạc trong video này* (Content ID) kết hợp nhận diện dấu vân tay âm thanh **Shazam v2** thuần Rust ngay trên thanh phát.

### Xem offline, Tải xuống & Hiệu năng
- **Thư viện Video offline tách biệt**: Mặc định bật ở mức 720p, tự động chuyển sang chế độ offline khi mất mạng, hỗ trợ chọn & mở thư mục trực tiếp, bảng **quản lý dung lượng ổ đĩa** (GB/% & biểu đồ Thanh/Tròn) kèm ngưỡng cảnh báo và giới hạn khóa tùy chỉnh.
- **Tải video đa luồng**: Hỗ trợ tải video chất lượng cao, đa luồng âm thanh & phụ đề qua `yt-dlp` và `FFmpeg`.
- **Hiệu năng gốc & Chuyển động mượt**: Khởi động tức thì nhờ trì hoãn tác vụ nền sau khi mở cửa sổ, truy vấn SQLite không chặn UI, ảo hóa danh sách động, `mimalloc` và hiệu ứng dựng bằng GPU trên Windows, Wayland & X11 (4 mức: **Tiêu chuẩn**, **Uyển chuyển**, **Tối giản**, **Tắt**).
- **16 ngôn ngữ đồng bộ**: Mặc định **Tiếng Việt** (`vi`), kèm `en`, `ar`, `az`, `de`, `es-419`, `fr`, `ja`, `kk`, `pl`, `pt`, `ru`, `tr`, `uk`, `zh-CN`, `zh-TW`.
- **Bảo mật nâng cao**: Không tự cập nhật ngầm; ghim phiên bản trình giải JS YouTube (`yt-dlp/ejs 0.9+`) kiểm tra SHA-256, chạy trong sandbox (Deno không cấp quyền kèm dự phòng sang QuickJS tích hợp).

---

## Hướng dẫn cài đặt

Tải bản phát hành mới nhất tại trang **[GitHub Releases](https://github.com/HuynhBio/TinyTube/releases)**.

### Windows

- **Bộ cài đặt (`.exe`)**: Tải file `TinyTube-*-setup.exe` và chạy để cài đặt tự động kèm biểu tượng Start Menu và giao thức `tinytube://`.
- **Bản nén (`.zip`)**: Giải nén vào thư mục bất kỳ và chạy `tinytube.exe` (đã đóng gói sẵn `libmpv-2.dll`, không cần cài thêm thư viện).

### Linux

Chọn định dạng phù hợp với bản phân phối của bạn:

- **AppImage (`.AppImage`) — Khuyên dùng cho mọi distro**: Đã tích hợp sẵn `libmpv` và `FFmpeg 9.1` bên trong, chạy ngay không cần cài thêm gói hệ thống:
  ```sh
  chmod +x TinyTube-*.AppImage
  ./TinyTube-*.AppImage
  ```
- **Debian / Ubuntu (`.deb`)**:
  ```sh
  sudo apt install ./tinytube_*_amd64.deb
  ```
- **Fedora / openSUSE / RHEL (`.rpm`)**:
  ```sh
  sudo dnf install ./tinytube-*.x86_64.rpm
  ```
- **Bản nén (`.tar.gz`)**: Giải nén và chạy script cài đặt cho người dùng hiện tại (không cần quyền root):
  ```sh
  tar -xzf TinyTube-*-linux-x86_64.tar.gz
  cd TinyTube-*-linux-x86_64
  ./install.sh
  # Để gỡ cài đặt: ./install.sh --uninstall
  ```
  > **Lưu ý cho bản `.tar.gz` / tự biên dịch trên Linux**: Cần có `libmpv` trên hệ thống để phát video:
  > - Debian / Ubuntu: `sudo apt install libmpv2` *(Ubuntu 22.04: `libmpv1`)*
  > - Fedora: `sudo dnf install mpv-libs`
  > - Arch Linux: `sudo pacman -S mpv`

### Chế độ di động (Portable)

Tạo một file rỗng tên `tinytube.portable` đặt cùng thư mục với file thực thi (`tinytube.exe` hoặc `tinytube`):

```powershell
# Windows (PowerShell)
New-Item -ItemType File -Path .\tinytube.portable
```
```sh
# Linux
touch ./tinytube.portable
```

Khi bật chế độ Portable, toàn bộ cấu hình & CSDL (`config/`), mô hình giọng nói (`tinyasr/`), công cụ (`yt-dlp/`, `ffmpeg/`) và video offline (`offline/`) được lưu gọn ngay trong thư mục ứng dụng. Xóa file `tinytube.portable` để quay về chế độ thông thường.

### Tiện ích mở nhanh từ trình duyệt (Userscript)

TinyTube cung cấp sẵn userscript tại [`userscript/tinytube.user.js`](userscript/tinytube.user.js) cho Tampermonkey / Violentmonkey:

1. Cài tiện ích **Tampermonkey** hoặc **Violentmonkey** trên trình duyệt.
2. Mở file [`tinytube.user.js`](https://raw.githubusercontent.com/HuynhBio/TinyTube/main/userscript/tinytube.user.js) để cài đặt.
3. Khi đang xem video, Shorts, kênh hoặc danh sách phát trên YouTube, bấm nút **Open in TinyTube** để mở thẳng trong ứng dụng TinyTube và **tiếp tục phát đúng thời điểm hiện tại** (qua giao thức `tinytube://`).

---

## Hướng dẫn sử dụng

### Đăng nhập, chế độ cục bộ & quyền riêng tư
- Bạn có thể sử dụng TinyTube **ngay lập tức không cần đăng nhập**: danh sách kênh đăng ký, lịch sử xem, Xem sau và danh sách phát được lưu cục bộ trong SQLite trên máy.
- Nếu muốn đồng bộ kênh đăng ký và lịch sử từ tài khoản YouTube, bấm nút **Đăng nhập** trên góc phải thanh trên cùng.
- Khi bấm **Đăng xuất**, TinyTube sẽ tự động xóa sạch toàn bộ dữ liệu tài khoản, danh sách đăng ký đồng bộ, lịch sử và cache để đảm bảo quyền riêng tư.

### Tab, đa cửa sổ & chế độ Ẩn danh
- **Mở video trong tab nền**: Nhấn **chuột giữa** hoặc **`Ctrl + Click`** vào bất kỳ video/kênh nào; các tab nền sẽ xếp nối tiếp theo đúng thứ tự mở.
- **Tách / gộp cửa sổ**: Kéo một tab ra ngoài để tách thành cửa sổ mới, hoặc kéo thả tab vào thanh tab của cửa sổ khác để gộp lại.
- **Tab ẩn danh (`Ctrl+Shift+N`)**: Mọi video đã xem và tìm kiếm trong tab ẩn danh sẽ không được lưu vào lịch sử.
- **Mở nhanh liên kết (`Ctrl+O`)**: Dán bất kỳ URL YouTube nào (video, Shorts, livestream, kênh, playlist) vào hộp thoại hoặc thẳng vào ô tìm kiếm để mở ngay.

### Tìm kiếm bằng giọng nói ngay trên máy
1. Bấm biểu tượng **micro** trong ô tìm kiếm hoặc nhấn **`Ctrl+Shift+S`**.
2. Ở lần đầu sử dụng, TinyTube sẽ tải gói mô hình nhận diện giọng nói cục bộ (~35 MB) và bộ nhận diện ngôn ngữ `tinylid` (~4.4 MB).
3. Nói trực tiếp bằng tiếng Việt, tiếng Anh hoặc trộn song ngữ; video đang phát sẽ tự động tắt tiếng trong lúc nghe.
4. Bấm chọn trực tiếp các **chip gợi ý YouTube** hiện ra ngay phía dưới, hoặc bấm pill ngôn ngữ (`VI` / `EN`) để chuyển nhanh ngôn ngữ nhận diện.

### Xem offline & tải xuống video
- **Cài đặt công cụ tải**: Để tải video trên 360p kèm âm thanh và phụ đề, mở **Cài đặt → Tải xuống** để TinyTube tự tải `yt-dlp` và `FFmpeg` (hoặc dùng bản đã cài sẵn trên hệ thống).
- **Video offline**: Lưu video vào thư viện **Video offline** (mặc định 720p) để xem không cần mạng. Khi mất kết nối Internet, TinyTube tự động chuyển sang chế độ offline.
- **Quản lý dung lượng**: Theo dõi dung lượng đã dùng (theo GB hoặc %, biểu đồ Thanh/Tròn) và đặt ngưỡng cảnh báo / giới hạn khóa dung lượng ngay trong **Cài đặt → Tải xuống**.

### Tùy biến giao diện & chủ đề
- Vào **Cài đặt → Giao diện** để:
  - Chọn 1 trong **5 phong cách giao diện** (`Obsidian`, `Cinema`, `Bento`, `Tiling`, `Editorial`).
  - Tạo **Chủ đề tùy chỉnh** trên 14 nhóm màu (thanh trượt HSLA trực tiếp, nhập mã `#RRGGBB`/`#RRGGBBAA`, xuất/nhập file JSON để chia sẻ).
  - Điều chỉnh **độ mờ nền cửa sổ** và **độ trong suốt độc lập cho từng lớp giao diện**.
  - Chọn mức hiệu ứng chuyển động (**Tiêu chuẩn**, **Uyển chuyển**, **Tối giản**, **Tắt**) và ngôn ngữ ứng dụng (16 ngôn ngữ).

### Vị trí lưu dữ liệu & sao lưu

| Chế độ / Hệ điều hành | Thư mục lưu dữ liệu (`settings.json`, `tinytube.db`, `offline/`,...) |
| :--- | :--- |
| **Windows** | `%APPDATA%\TinyTube` |
| **Linux** | `~/.local/share/TinyTube` *(hoặc `$XDG_DATA_HOME/TinyTube`)* |
| **Portable** | Thư mục chứa file thực thi (`config/`, `offline/`, `tinyasr/`, `yt-dlp/`, `ffmpeg/`) |
| **Tùy chỉnh** | Đặt biến môi trường `TINYTUBE_DATA_DIR` trỏ đến thư mục mong muốn |

---

## Phím tắt mặc định

Mọi phím tắt đều có thể xem, tìm kiếm và tùy chỉnh lại trong **Cài đặt → Phím tắt** (`Ctrl+,`).

<details>
<summary><b>Phát lại (Playback)</b></summary>

| Phím tắt | Chức năng |
| :--- | :--- |
| `K` *(hoặc `Space`)* | Phát / Tạm dừng |
| `←` / `→` | Tua lùi / Tua tới ngắn |
| `J` / `L` | Tua lùi 10 giây / Tua tới 10 giây |
| `↑` / `↓` | Tăng / Giảm âm lượng |
| `M` | Tắt tiếng / Bật tiếng |
| `C` | Bật / Tắt phụ đề (CC) |
| `Shift+C` | Bật / Tắt dịch phụ đề theo thời gian thực |
| `<` / `>` | Giảm / Tăng tốc độ phát |
| `Backspace` | Đặt lại tốc độ phát về 1x |
| `Ctrl+Shift+↑` / `↓` | Tăng / Giảm chất lượng video |
| `Shift+L` | Bật / Tắt lặp video |
| `Shift+S` | Chụp ảnh màn hình khung hình video |
| `Shift+E` | Nhảy về mép trực tiếp (Live) |
| `,` / `.` | Lùi / Tiến từng khung hình (khi tạm dừng) |
| `Ctrl+←` / `Ctrl+→` | Chương trước / Chương tiếp theo |
| `Shift+P` / `Shift+N` | Video trước / Video tiếp theo |
| `A` | Chuyển chế độ Chỉ phát âm thanh |
| `Shift+A` / `Shift+B` / `Shift+X` | Lặp A-B: đánh dấu A / đánh dấu B / xóa lặp |

</details>

<details>
<summary><b>Giao diện trình phát (Player view)</b></summary>

| Phím tắt | Chức năng |
| :--- | :--- |
| `F` | Toàn màn hình |
| `T` | Chế độ rạp chiếu phim (Theater) |
| `'` | Lấp đầy cửa sổ |
| `I` | Trình phát thu nhỏ (Miniplayer) |
| `Z` | Đổi tỷ lệ khung hình (Aspect ratio) |
| `R` | Xoay video |
| `Shift+I` | Thống kê chi tiết (Stats for nerds) |

</details>

<details>
<summary><b>Điều hướng & Ứng dụng (Navigation & App)</b></summary>

| Phím tắt | Chức năng |
| :--- | :--- |
| `/` | Trỏ vào ô tìm kiếm |
| `Ctrl+Shift+S` | Bật tìm kiếm bằng giọng nói |
| `Ctrl+B` | Ẩn / Hiện thanh bên (Sidebar) |
| `Ctrl+R` | Tải lại trang |
| `Alt+←` / `Alt+→` | Quay lại / Tiến tới |
| `Ctrl+T` | Mở tab mới |
| `Ctrl+Shift+N` | Mở tab ẩn danh mới |
| `Ctrl+W` | Đóng tab hiện tại |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Chuyển tab tiếp theo / tab trước |
| `Ctrl+N` | Mở cửa sổ mới |
| `Ctrl+O` | Mở nhanh liên kết YouTube |
| `Ctrl+,` | Mở Cài đặt |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Phóng to / Thu nhỏ / Đặt lại tỷ lệ giao diện |

</details>

---

## Biên dịch từ mã nguồn

Yêu cầu **Rust 1.92+**.

### Windows
Chạy script tự động kiểm tra phụ thuộc (Rust 1.92+, MSVC Build Tools, Windows SDK, `libmpv-2.dll`) và biên dịch:

```powershell
git clone https://github.com/HuynhBio/TinyTube.git
cd TinyTube
.\tools\build-windows.ps1            # Kiểm tra phụ thuộc & build release
.\tools\build-windows.ps1 -CheckOnly # Chỉ kiểm tra phụ thuộc
.\tools\build-windows.ps1 -Package   # Build release + đóng gói ZIP / setup.exe
```

Hoặc chạy trực tiếp `cargo build --release` (`build.rs` tự động tìm hoặc tải sẵn `libmpv-2.dll`; script tự build bản tối giản < 10 MB tại `tools/mpv-minimal/build-libmpv-windows.sh`).

### Linux (Ubuntu / Debian / Fedora / Arch / openSUSE)
Chạy script tự động kiểm tra đầy đủ thư viện hệ thống (`pkg-config`, Wayland/X11, Vulkan, OpenSSL, zstd, ALSA, `libmpv`) và gợi ý lệnh cài đặt theo distro nếu thiếu:

```sh
git clone https://github.com/HuynhBio/TinyTube.git
cd TinyTube
chmod +x tools/build-linux.sh
./tools/build-linux.sh               # Kiểm tra phụ thuộc & build release
./tools/build-linux.sh --check-only  # Chỉ kiểm tra phụ thuộc
./tools/build-linux.sh --package     # Build release + đóng gói .tar.gz
```

### Biên dịch không kèm tìm kiếm bằng giọng nói
Để loại bỏ `tinyasr` / `cpal` (giảm kích thước file thực thi), thêm cờ `--no-default-features`:

```powershell
cargo build --release --no-default-features
```

---

## Giấy phép & Đóng góp

- **TinyTube**: Phát hành theo **[GNU General Public License v3.0 trở lên (GPL-3.0-or-later)](LICENSE)**.
- **Bản quyền mã nguồn gốc & bên thứ ba**: Xem thông báo MIT gốc và danh sách giấy phép các thành phần tích hợp (`tinyasr`, `libmpv`, `GPUI`,...) tại [assets/licenses/THIRD_PARTY_LICENSES.md](assets/licenses/THIRD_PARTY_LICENSES.md).
- **Đóng góp**: Mọi báo lỗi, góp ý tính năng và Pull Request đều được hoan nghênh — xem [CONTRIBUTING.md](CONTRIBUTING.md).

*Dự án độc lập, không liên kết với YouTube hay Google.*
