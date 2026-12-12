// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in Vietnamese.

use super::Texts;

pub const VI: Texts = Texts {
    waiting: "Đang kết nối…",
    code_hint: "Nhập mã này trên máy tính",
    disconnected: "Đang kết nối lại…",
    unreached: "Đang kết nối lại…",
    network_refused: "Trình duyệt này không cho trang truy cập các thiết bị trong mạng của \
                      bạn. Hãy mở trang của chính máy tính bằng nút bên dưới, không cần cấp \
                      quyền; hoặc cho phép tại đây: nhấp vào biểu tượng bên trái địa chỉ, rồi \
                      chọn Cài đặt trang web, Quyền truy cập mạng cục bộ, Cho phép. Sau đó \
                      trang sẽ tự kết nối.",
    network_refused_phone: "Trình duyệt này không cho trang truy cập các thiết bị trong mạng \
                            của bạn. Hãy mở trang của chính máy tính bằng nút bên dưới, không \
                            cần cấp quyền; hoặc cho phép tại đây: mở menu trình duyệt (⋮), Cài \
                            đặt, Cài đặt trang web, Quyền truy cập mạng cục bộ, rồi cho phép \
                            trang này. Sau đó trang sẽ tự kết nối.",
    network_ask: "Trình duyệt đang hỏi trang này có được truy cập các thiết bị trong mạng của \
                  bạn không: nhấn Cho phép, trang sẽ tự kết nối. Nếu không thấy câu hỏi, hãy \
                  mở trang của máy tính.",
    open_computer: "Mở trang của máy tính",
    failed: "Kết nối thất bại",
    scan: "Quét mã QR mà máy tính hiển thị để kết nối.",
    stopped: "Máy tính đã ngừng chia sẻ màn hình.",
    preparing: "Đang chuẩn bị…",
    replaced: "Một thiết bị khác đã lấy màn hình này.",
    take_back: "Lấy lại",
    replaced_by_tab: "Vitral đang mở ở một thẻ khác của trình duyệt này.",
    use_here: "Dùng ở đây",
    unpaired: "Chưa ghép nối xong: mã không được nhập kịp, bị sai, hoặc một thiết bị khác đã \
               yêu cầu ghép nối.",
    new_code: "Hiện mã mới",
    ended: "Đã ngắt kết nối.",
    lost: "Mất kết nối với máy tính.",
    not_found: "Không tìm thấy máy tính. Hãy kiểm tra Vitral vẫn đang chia sẻ và cả hai thiết bị cùng kết nối một mạng Wi-Fi.",
    connect_again: "Kết nối lại",
};
