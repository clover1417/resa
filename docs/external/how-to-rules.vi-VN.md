## Mỗi dòng một quy tắc

Nhấn **Ctrl+4** để mở **Quy tắc**. Resa tự động lưu thay đổi. Tải lại trang rồi mở **Hoạt động**. Quy tắc bạn viết xuất hiện dưới tên **My rules**.

## Cùng một trình phát trên hai trang web

Tôi nhấn **Cho phép tên miền** để xem video bài giảng. Thế là trang bán hàng cũng tải được mọi thứ từ máy chủ đó. Tôi chỉ cần cho phép trang bài học tải một tệp.

![Xem cách sửa ngoại lệ rồi đối chiếu hai yêu cầu trong mục Hoạt động](../rule-demo.vi-VN.gif)

Giữ nguyên dòng đầu tiên. Thay ngoại lệ `@@||localhost^` bằng dòng thứ hai trong ví dụ sau:

```text
||localhost/player.js$script
@@||localhost/player.js$script,domain=lesson.example
```

Dòng đầu chặn tệp JavaScript. Dòng bắt đầu bằng `@@` cho phép trang bài học tải tệp đó. Trong ví dụ, trang bán hàng nhận mã **403**, còn trang bài học nhận mã **200**. Tôi thêm `?from=` vào địa chỉ để bạn dễ phân biệt hai yêu cầu. Resa dựa vào địa chỉ trang gửi yêu cầu để áp dụng ngoại lệ.

Khi sửa quy tắc của bạn, mở **Hoạt động** để xem tên máy chủ, đường dẫn và **Trang giới thiệu**. Nếu bộ lọc chặn cả khung nội dung nhúng, dùng `subdocument`:

```text
@@||media.example.org^$subdocument,domain=news.example.org
```

Nếu khung đã hiện mà video vẫn chưa phát, tìm xem yêu cầu tải tệp JavaScript hoặc video nào còn bị chặn.

## Chặn máy chủ hoặc trang web

```text
||ads.example.org^
```

`||` bắt đầu đối chiếu từ đầu tên miền hoặc tên miền con. Ký tự `^` khớp với dấu phân cách hoặc cuối địa chỉ. Quy tắc này chặn cả `cdn.ads.example.org` và bỏ qua `ads.example.org.uk`.

Nếu bạn tự nhập địa chỉ vào trình duyệt, hãy dùng `$document` để chặn trang mở trực tiếp:

```text
||example.org^$document
```

## Nội dung hiện lên rồi biến mất

```text
example.org##.ad-banner
```

Quy tắc này ẩn phần tử có lớp CSS `ad-banner`. Trình duyệt vẫn có thể tải nội dung bên trong.

Thử thêm `@@||example.org^$generichide` để tắt các quy tắc ẩn phần tử dùng chung trên trang đó. Thay bằng `@@||example.org^$elemhide` để tắt cả các quy tắc ẩn phần tử dành riêng cho trang. Resa vẫn lọc yêu cầu mạng trong cả hai trường hợp. Xóa dòng vừa thêm khi thử xong.

## Ghi lại lý do sửa quy tắc

Thêm `!` vào đầu dòng để biến dòng đó thành chú thích. Vài tháng sau mở lại, tôi còn biết vì sao mình bỏ quy tắc cũ.

```text
! Máy chủ này giờ có cả video bài giảng. Chỉ chặn thư mục quảng cáo.
! ||media.example.org^
||media.example.org/ads/
```

Resa hỗ trợ một phần cú pháp trong [hướng dẫn của AdGuard](https://adguard.com/kb/general/ad-filtering/create-own-filters/) và [bảng tra cứu của Adblock Plus](https://adblockplus.org/filter-cheatsheet).
