<p align="center">
  <img src="assets/logo.png" alt="TinyTube" width="110">
</p>

<h1 align="center">TinyTube</h1>

<p align="center">
  Ứng dụng YouTube gốc (native) siêu nhanh, không quảng cáo và tôn trọng quyền riêng tư cho <b>Windows</b> và <b>Linux</b>.<br>
  Xây dựng bằng Rust, <a href="https://www.gpui.rs">GPUI</a> và <a href="https://mpv.io">libmpv</a> — nhánh tách ra phát triển từ <b>Stream Tube Desktop v1.0.7</b>.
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

- **Bản nén (`.7z`)**: Giải nén vào thư mục bất kỳ (bằng 7-Zip, WinRAR hoặc Windows Explorer) và chạy `tinytube.exe` (đã đóng gói sẵn `libmpv-2.dll`, không cần cài thêm thư viện).

### Linux

- **Bản nén (`.7z`)**: Giải nén vào thư mục bất kỳ rồi chạy trực tiếp `./tinytube` (hoặc chạy `./install.sh` nếu có đi kèm để tạo lối tắt ứng dụng cho người dùng hiện tại, không cần quyền root):
  ```sh
  7z x TinyTube-*-linux-*.7z
  cd TinyTube-*
  chmod +x tinytube
  ./tinytube
  ```
- **Yêu cầu thư viện runtime**: Cần có `libmpv` để phát video, cùng các thư viện hệ thống liên kết động (`openssl`, `sqlite3` — thường đã cài sẵn trên hầu hết distro) và driver Vulkan (như `mesa-vulkan-drivers` nếu hệ thống chưa có):
  - **Debian / Ubuntu**: `sudo apt install libmpv2 libsqlite3-0` *(Ubuntu 22.04: `libmpv1`)*
  - **Fedora / RHEL**: `sudo dnf install mpv-libs sqlite-libs`
  - **Arch Linux / Manjaro**: `sudo pacman -S mpv sqlite`
  - **openSUSE**: `sudo zypper install libmpv2 libsqlite3-0`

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

Yêu cầu chung: **Rust 1.92+** và **Git**.

### Cách 1: Dùng script tự động (khuyên dùng)

Hai script tự động kiểm tra phiên bản Rust, trình biên dịch, thư viện hệ thống (`openssl`, `sqlite3`, Wayland/X11/Vulkan...), `libmpv`, `7-Zip` và gợi ý chính xác lệnh cài gói nếu thiếu. Cả hai mặc định truyền `--locked` để đảm bảo build tái lập đúng theo `Cargo.lock`:

* **Windows (PowerShell)**:
  ```powershell
  git clone https://github.com/HuynhBio/TinyTube.git
  cd TinyTube
  .\tools\build-windows.ps1                          # Kiểm tra phụ thuộc & build release (--locked)
  .\tools\build-windows.ps1 -MinSize                 # Build tối ưu dung lượng (release-min + nightly build-std)
  .\tools\build-windows.ps1 -MinSize -Package        # Build tối ưu dung lượng & đóng gói .7z vào dist\
  .\tools\build-windows.ps1 -Target x86_64-pc-windows-msvc -Package
  .\tools\build-windows.ps1 -CheckOnly               # Chỉ kiểm tra phụ thuộc (thêm -MinSize để kiểm tra nightly)
  .\tools\build-windows.ps1 -NoVoiceSearch           # Bỏ tìm kiếm giọng nói (tinyasr/cpal)
  .\tools\build-windows.ps1 -Test -Package           # Build, chạy test & đóng gói .7z vào dist\
  .\tools\build-windows.ps1 -Package -Installer      # Đóng gói thêm bộ cài setup.exe (nếu có Inno Setup 6)
  ```

* **Linux (Ubuntu / Debian / Fedora / Arch / openSUSE)**:
  ```sh
  git clone https://github.com/HuynhBio/TinyTube.git
  cd TinyTube
  chmod +x tools/build-linux.sh
  ./tools/build-linux.sh                             # Kiểm tra phụ thuộc & build release (--locked)
  ./tools/build-linux.sh --min-size                  # Build tối ưu dung lượng (release-min + nightly build-std)
  ./tools/build-linux.sh --min-size --package        # Build tối ưu dung lượng & đóng gói .7z vào dist/
  ./tools/build-linux.sh --target x86_64-unknown-linux-gnu --package
  ./tools/build-linux.sh --check-only                # Chỉ kiểm tra phụ thuộc (thêm --min-size để kiểm tra nightly)
  ./tools/build-linux.sh --no-voice-search           # Bỏ tìm kiếm giọng nói (tinyasr/cpal/ALSA)
  ./tools/build-linux.sh --test --package            # Build, chạy test & đóng gói .7z vào dist/
  ```
  > **Lưu ý đóng gói `.7z`**: Script dùng `7z` / `7zz` (nén LZMA2 tối đa `-mx=9 -mfb=64 -md=64m -ms=on`). Nếu máy chưa cài 7-Zip (`winget install 7zip.7zip` trên Windows; `p7zip-full` / `7zip` trên Linux), script sẽ tự dự phòng sang `.zip` (Windows) hoặc `.tar.gz` (Linux).

---

### Cách 2: Biên dịch thủ công hoàn toàn

#### Windows (thủ công)

1. **Cài đặt công cụ bắt buộc**:
   * **Rust 1.92+**: tải từ [rustup.rs](https://rustup.rs) hoặc `winget install Rustlang.Rustup` *(nếu đã cài, chạy `rustup update stable`)*.
   * **Visual Studio Build Tools (C++ x64) & Windows 10/11 SDK**: cài workload **Desktop development with C++** (cần `cl.exe`, `link.exe` và `rc.exe` để nhúng icon/manifest qua `embed-resource`).
   * **Git**: `winget install Git.Git`.
   * **7-Zip *(tùy chọn, để đóng gói `.7z`)***: `winget install 7zip.7zip`.

2. **Tải mã nguồn & chuẩn bị `libmpv-2.dll`**:
   ```powershell
   git clone https://github.com/HuynhBio/TinyTube.git
   cd TinyTube
   ```
   * Khi build, `build.rs` sẽ tự tìm `libmpv-2.dll` trong `third_party\mpv\`, `PATH` hoặc tự tải bản đã ghim SHA-256 rồi copy vào thư mục đầu ra.
   * Nếu muốn tự đặt `libmpv-2.dll` vào `third_party\mpv\` và tắt tự tải, đặt `$env:TINYTUBE_SKIP_DLL_FETCH = "1"`.
   * Nếu muốn tự biên dịch bản `libmpv-2.dll` tối giản (< 10 MB, không phụ thuộc Vulkan/MinGW DLL) bằng MSYS2, chạy `bash tools/mpv-minimal/build-libmpv-windows.sh`.

3. **Biên dịch, kiểm thử & chạy**:
   * **Bản `release` tiêu chuẩn (Rust `stable`)**:
     ```powershell
     cargo build --release --locked
     cargo test --release --locked
     .\target\release\tinytube.exe
     ```
   * **Bản tối ưu dung lượng (`--profile release-min` + `std` tối giản, Rust nightly khóa cứng ngày trong [`tools/rust-nightly-toolchain.txt`](tools/rust-nightly-toolchain.txt))**:
     ```powershell
     # Cài đúng bản nightly đã khóa cứng kèm rust-src (chỉ cần chạy 1 lần)
     rustup toolchain install nightly-2026-12-29 --component rust-src

     # Luôn chỉ định rõ --target và --locked
     $env:RUSTFLAGS = "-Zunstable-options -C panic=immediate-abort -Zlocation-detail=none"
     cargo +nightly-2026-12-29 build `
       --profile release-min `
       --target x86_64-pc-windows-msvc `
       --locked `
       -Z build-std=std,panic_abort `
       -Z build-std-features=optimize_for_size
     Remove-Item Env:RUSTFLAGS
     # File kết quả: target\x86_64-pc-windows-msvc\release-min\tinytube.exe
     ```

4. **Đóng gói `.7z` thủ công *(tùy chọn)***:
   ```powershell
   # Gom tinytube.exe, libmpv-2.dll, README.md, LICENSE và assets\licenses\* vào thư mục TinyTube-0.1.0-windows-x64 rồi nén:
   7z a -t7z -m0=lzma2 -mx=9 -mfb=64 -md=64m -ms=on dist\TinyTube-0.1.0-windows-x64.7z TinyTube-0.1.0-windows-x64
   ```

#### Linux (thủ công)

1. **Cài đặt Rust 1.92+**:
   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   # Hoặc nếu đã cài rustup:
   rustup update stable
   ```

2. **Cài đặt toàn bộ thư viện phát triển & runtime theo bản phân phối**:
   * **Ubuntu / Debian**:
     ```sh
     sudo apt-get update
     sudo apt-get install -y \
       build-essential pkg-config cmake clang git \
       libfontconfig1-dev libfreetype-dev libwayland-dev \
       libxkbcommon-dev libxkbcommon-x11-dev \
       libx11-dev libx11-xcb-dev libxcb1-dev libxcb-xkb-dev \
       libvulkan-dev libssl-dev libsqlite3-dev libzstd-dev libasound2-dev \
       libmpv2 mesa-vulkan-drivers p7zip-full
     # Lưu ý: trên Ubuntu 22.04 thay `libmpv2` bằng `libmpv1`
     ```
   * **Fedora / RHEL**:
     ```sh
     sudo dnf install -y \
       gcc gcc-c++ make pkgconf-pkg-config cmake clang git \
       fontconfig-devel freetype-devel wayland-devel \
       libxkbcommon-devel libxkbcommon-x11-devel \
       libX11-devel libxcb-devel vulkan-loader-devel \
       openssl-devel sqlite-devel libzstd-devel alsa-lib-devel \
       mpv-libs mesa-vulkan-drivers p7zip-plugins
     ```
   * **Arch Linux / Manjaro**:
     ```sh
     sudo pacman -S --needed \
       base-devel pkgconf cmake clang git \
       fontconfig freetype2 wayland libxkbcommon libxkbcommon-x11 \
       libx11 libxcb vulkan-icd-loader openssl sqlite zstd alsa-lib \
       mpv mesa 7zip
     ```
   * **openSUSE**:
     ```sh
     sudo zypper install -y \
       gcc gcc-c++ make pkg-config cmake clang git \
       fontconfig-devel freetype2-devel wayland-devel \
       libxkbcommon-devel libxkbcommon-x11-devel \
       libX11-devel libxcb-devel vulkan-devel \
       libopenssl-devel sqlite3-devel libzstd-devel alsa-devel \
       libmpv2 7zip
     ```
   * **NixOS / Nix Flakes**: hỗ trợ sẵn qua [flake.nix](flake.nix):
     ```sh
     nix build        # Biên dịch gói cài đặt hoàn chỉnh
     nix develop      # Mở dev shell có sẵn Rust và toàn bộ thư viện
     ```

3. **Biên dịch, kiểm thử & chạy**:
   * **Bản `release` tiêu chuẩn (Rust `stable`)**:
     ```sh
     git clone https://github.com/HuynhBio/TinyTube.git
     cd TinyTube
     cargo build --release --locked
     cargo test --release --locked
     ./target/release/tinytube
     ```
   * **Bản tối ưu dung lượng (`--profile release-min` + `std` tối giản, Rust nightly khóa cứng ngày trong [`tools/rust-nightly-toolchain.txt`](tools/rust-nightly-toolchain.txt))**:
     ```sh
     # Cài đúng bản nightly đã khóa cứng kèm rust-src (chỉ cần chạy 1 lần)
     rustup toolchain install nightly-2026-12-29 --component rust-src

     # Luôn chỉ định rõ --target và --locked
     RUSTFLAGS="-Zunstable-options -C panic=immediate-abort -Zlocation-detail=none" \
       cargo +nightly-2026-12-29 build \
         --profile release-min \
         --target x86_64-unknown-linux-gnu \
         --locked \
         -Z build-std=std,panic_abort \
         -Z build-std-features=optimize_for_size
     # File kết quả: target/x86_64-unknown-linux-gnu/release-min/tinytube
     ```
   * **Đóng gói `.7z` thủ công *(tùy chọn)***:
     ```sh
     # Gom tinytube, tinytube.png (từ assets/logo.png), packaging/linux/tinytube.desktop,
     # packaging/linux/install.sh, LICENSE và README.md vào thư mục TinyTube-0.1.0-linux-x86_64 rồi nén:
     7z a -t7z -m0=lzma2 -mx=9 -mfb=64 -md=64m -ms=on dist/TinyTube-0.1.0-linux-x86_64.7z TinyTube-0.1.0-linux-x86_64
     ```
   > **Mẹo trên Linux**: Bạn có thể ép backend hiển thị bằng `TINYTUBE_BACKEND=x11 ./target/release/tinytube` hoặc `TINYTUBE_BACKEND=wayland ./target/release/tinytube`. Để tạo lối tắt ứng dụng cho người dùng hiện tại, đặt `tinytube`, `tinytube.png`, `tinytube.desktop` và `install.sh` vào cùng thư mục rồi chạy `./install.sh`.

#### Tùy chọn biên dịch bổ sung
* **Khác biệt giữa `[profile.release]` và `[profile.release-min]`**:
  - `[profile.release]`: dùng với Rust `stable` mặc định, cân bằng tốc độ biên dịch và dung lượng.
  - `[profile.release-min]`: tách riêng trong `Cargo.toml` với `lto = "fat"`, `opt-level = "z"`, `strip = "symbols"`, tắt `overflow-checks`/`debug-assertions`, thiết kế để kết hợp cùng bản nightly khóa cứng (`nightly-2026-12-29`) và `-Z build-std=std,panic_abort` nhằm giảm tối đa dung lượng file thực thi.
* **Không kèm tìm kiếm bằng giọng nói (`--no-default-features`)**: Loại bỏ `tinyasr` / `cpal` (giảm thêm ~1–2 MB; trên Linux không cần cài `libasound2-dev` / `alsa-lib-devel`):
  ```sh
  cargo build --release --locked --no-default-features
  ```
* **Công cụ runtime tùy chọn**: Cài thêm `yt-dlp` và `ffmpeg` (để tải video trên 360p) hoặc để TinyTube tự tải trong **Cài đặt → Tải xuống**. `deno` là tùy chọn (TinyTube có sẵn QuickJS tích hợp để giải thử thách JS YouTube).

---

## Giấy phép & Đóng góp

- **TinyTube**: Nhánh tách ra phát triển từ **Stream Tube Desktop v1.0.7**, phát hành theo **[GNU General Public License v3.0 trở lên (GPL-3.0-or-later)](LICENSE)**.
- **Bản quyền mã nguồn gốc & bên thứ ba**: Xem thông báo MIT gốc và danh sách giấy phép các thành phần tích hợp (`tinyasr`, `libmpv`, `GPUI`,...) tại [assets/licenses/THIRD_PARTY_LICENSES.md](assets/licenses/THIRD_PARTY_LICENSES.md).
- **Đóng góp**: Mọi báo lỗi, góp ý tính năng và Pull Request đều được hoan nghênh — xem [CONTRIBUTING.md](CONTRIBUTING.md).

*Dự án độc lập, không liên kết với YouTube hay Google.*
