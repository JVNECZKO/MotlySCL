# Các thiếu sót và hạng mục cần sửa / nâng cấp cho `motly-auth-api` (`motlysuana.org`)

Tài liệu này tổng hợp những điểm chưa tối ưu và thiếu sót đã kiểm chứng trực tiếp từ mã nguồn [`motly-auth-api`](https://github.com/motly-suana/motly-auth-api) khi kết nối với **MotlySCL v1.6.0** (đặc biệt cho tài khoản **SoundCloud Go+**).

> **Lưu ý:** Phía client **MotlySCL v1.6.0** đã tự bọc lớp bảo vệ (lọc bỏ URL preview 30 giây, dọn cache 30s cũ, bổ sung `access=playable,preview,blocked` và hydrate `full_duration` qua `api-v2`, ưu tiên `storage.scnative.space` + Zaycev + `yt-dlp`) nên vẫn hoạt động ngay cả khi server chưa sửa. Tuy nhiên, xử lý các điểm dưới đây ở backend sẽ giúp giảm request thừa, hết 100% lỗi preview 30s ở nguồn và đầy đủ danh sách hơn.

---

## 1. [Cao] `GET /tracks/{urn}/stream` 302-redirect sang clip preview 30 giây thay vì trả `404`

- **Vị trí:** `internal/httpapi/stream.go` (`stream`, `directStreamRedirect`, `resolveToCDN`)
- **Hiện trạng:**
  1. `pickStreamURL` gọi `GET /tracks/{urn}/streams` và chỉ duyệt các key đầy đủ trong `hqOrder` / `sqOrder` (`hls_aac_160_url`, `hls_aac_96_url`, `hls_mp3_128_url`, `http_mp3_128_url`). Nếu bài Go+ bị SoundCloud khóa stream trên Public OAuth app (`preview_mp3_128_url`), hàm trả `errNoStream`.
  2. Nhưng ngay sau đó trong `stream()`, khi gặp `errNoStream` (hoặc `*upstreamError`), server gọi tiếp `a.directStreamRedirect(r, s, urn)` (`GET /tracks/{urn}/stream`). Endpoint này của SoundCloud trả `302` về **bản preview 30 giây** (`cf-preview-media.sndcdn.com/preview/0/30/...` hoặc `/playlist/0/30/...`), và server trả thẳng `302 Found` đó cho client — trái với comment trong file (*"previews are never used because a 30-second clip is not a playable result"*).
  3. Ngoài ra, `app_test.go` (`TestStreamPreviewOnlyTrackIsNotServed`) mới chỉ giả lập `/tracks/{urn}/streams` trả `preview_mp3_128_url` mà chưa giả lập `/tracks/{urn}/stream` trả `302` về preview nên unit test đã không bắt được trường hợp này.
- **Cách sửa đề xuất:**
  - Tạo hàm `isPreviewURL(raw string) bool` kiểm tra các mẫu preview (`/preview/`, `/0/30/`, `cf-preview-media.sndcdn.com`, `preview_mp3`).
  - Trong `directStreamRedirect` và/hoặc trước khi `w.Header().Set("Location", final)`, nếu `isPreviewURL(final)` đúng thì trả về `errNoStream` (`404 no_full_stream`) thay vì `302`.
  - Cập nhật `fakeSC` trong `internal/httpapi/app_test.go` thêm route `GET /tracks/{urn}/stream` trả `302` trỏ tới `/preview/0/30/...` cho track 404 để test bao phủ đúng thực tế.

---

## 2. [Cao] Thiếu `access=playable,preview,blocked` trong phân trang Likes & Playlists

- **Vị trí:** `internal/httpapi/proxy.go` (`fetchPage`)
- **Hiện trạng:**
  - `fetchPage` hiện chỉ gửi:
    ```go
    url.Values{
        "limit":               {strconv.Itoa(limit)},
        "linked_partitioning": {"true"},
    }
    ```
  - Khi không truyền tham số `access`, SoundCloud Public API mặc định có thể ẩn các bài Go+ / bài giới hạn vùng mang trạng thái `blocked` khỏi `/me/likes/tracks`, `/me/playlists` hoặc `/me/likes/playlists`.
  - Đồng thời, một số bài Go+ trả về từ Public API v1 chỉ có `duration: 30000` (preview 30s) và thiếu `full_duration`.
- **Cách sửa đề xuất:**
  - Thêm `"access": {"playable,preview,blocked"}` vào `url.Values` trong `fetchPage`.

---

## 3. [Trung bình] Chưa thử hết các URL thay thế trong `/tracks/{urn}/streams` & thiếu fallback trên `429`/`401`

- **Vị trí:** `internal/httpapi/stream.go` (`stream`, `pickStreamURL`, `hqOrder`, `sqOrder`)
- **Hiện trạng:**
  1. `pickStreamURL` chỉ lấy **1 URL đầu tiên** khớp `order` (ví dụ `hls_aac_160_url`). Nếu URL đó khi gọi `resolveToCDN` lại trả `404`/`403` (trong khi `hls_aac_96_url` hoặc `hls_mp3_128_url` vẫn phát được), hàm `stream()` nhảy thẳng sang `directStreamRedirect` chứ không thử các URL còn lại trong `order`.
  2. Điều kiện ở dòng `if errors.Is(err, errNoStream) || errors.As(err, &ue)` gọi `directStreamRedirect` cho **mọi** `*upstreamError` (kể cả `429 Too Many Requests` hoặc `502`), làm tốn thêm 1 request lên SoundCloud khi đang bị rate-limit.
  3. `hqOrder` / `sqOrder` chưa bao gồm `hls_aac_256_url` (nếu có) và `hls_opus_64_url` (fallback cuối khi MP3/AAC vắng mặt).
- **Cách sửa đề xuất:**
  - Duyệt qua **toàn bộ** `order` theo thứ tự ưu tiên; với mỗi URL tìm được trong `streams`, gọi `resolveToCDN` và chỉ chuyển sang `directStreamRedirect` nếu tất cả đều trả `errNoStream` hoặc `403`/`404`.
  - Không gọi `directStreamRedirect` khi gặp `429` (`http.StatusTooManyRequests`) hoặc `401`.
  - Thêm `"hls_aac_256_url"` vào đầu `hqOrder` và `"hls_opus_64_url"` vào cuối danh sách dự phòng.

---

## 4. [Trung bình] Thiếu endpoint tra cứu track (`/tracks/{urn}` / `/tracks`) có xác thực user

- **Vị trí:** `internal/httpapi/app.go`, `internal/httpapi/proxy.go`
- **Hiện trạng:**
  - `Routes()` hiện chỉ có `GET /me`, `GET /me/likes/*`, `GET /me/playlists`, `POST/DELETE /likes/tracks/{urn}`, `PUT/DELETE/GET followings`, và `GET /tracks/{urn}/stream`.
  - Không có endpoint lấy thông tin chi tiết track (hoặc batch `?ids=`) bằng token của người dùng đã đăng nhập, nên `MotlySCL` phải tự gọi ẩn danh qua `api-v2.soundcloud.com/tracks` để lấy `full_duration`, `publisher_metadata.artist`, `policy`/`monetization_model`.
- **Cách sửa đề xuất:**
  - Cân nhắc bổ sung `GET /tracks/{urn}` (proxy có OAuth tới SoundCloud `/tracks/{urn}`) nếu muốn chuẩn hóa 100% luồng dữ liệu qua gateway và giữ đúng quyền `access` theo tài khoản Go+ của user.

---

## 5. [Nhỏ] Kiểm tra lại lưu trữ session đa instance & naming JSON

- **Vị trí:** `internal/httpapi/auth.go`, `cmd/server/main.go`, `internal/config/config.go`
- **Chi tiết:**
  - `GET /auth/login/status` trả `session_id` (snake_case), trong khi một số client theo chuẩn `scnative` cũ đọc `sessionId` (camelCase). `MotlySCL >= v1.6.0` đã hỗ trợ cả hai (`serde(alias)`), nhưng nếu muốn hỗ trợ client cũ khác bạn có thể giữ `session_id` và ghi rõ trong tài liệu API (hoặc cân nhắc tương thích).
  - `Store` giữ pending PKCE logins và pagination cursors trong RAM (chỉ session đã hoàn tất mới đồng bộ Upstash nếu cấu hình `UPSTASH_REDIS_REST_*`). Nếu deploy nhiều machine/replica (ví dụ trên Fly.io scale > 1 machine), cần đảm bảo chỉ chạy 1 instance cho `/auth/callback` & `/auth/login/status` hoặc đồng bộ luôn pending login lên Redis để tránh lỗi `400 Sign-in link expired` khi callback rơi vào machine khác.
