// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in Traditional Chinese.

use super::Texts;

pub const ZH_HANT: Texts = Texts {
    waiting: "連線中…",
    code_hint: "請在電腦上輸入這組代碼",
    disconnected: "正在重新連線…",
    unreached: "正在重新連線…",
    network_refused: "這個瀏覽器不允許此頁面存取你網路中的裝置。請用下方按鈕開啟電腦本身的頁面，\
                      不需要任何權限；或在這裡允許：點選網址左側的圖示，然後依序選擇「網站設定」、\
                      「區域網路存取權」、「允許」。頁面隨後會自動連線。",
    network_refused_phone: "這個瀏覽器不允許此頁面存取你網路中的裝置。請用下方按鈕開啟電腦本身\
                            的頁面，不需要任何權限；或在這裡允許：開啟瀏覽器選單 (⋮)，依序選擇\
                            「設定」、「網站設定」、「區域網路存取權」，然後允許這個網站。頁面\
                            隨後會自動連線。",
    network_ask: "瀏覽器正在詢問是否允許此頁面存取你網路中的裝置：輕觸「允許」，頁面就會自動連線。\
                  如果沒有出現詢問，請開啟電腦的頁面。",
    open_computer: "開啟電腦的頁面",
    failed: "連線失敗",
    scan: "掃描電腦顯示的 QR 圖碼即可連線。",
    stopped: "電腦已停止分享畫面。",
    preparing: "準備中…",
    replaced: "另一部裝置已接手這個畫面。",
    take_back: "重新接手",
    replaced_by_tab: "Vitral 已在這個瀏覽器的另一個分頁中開啟。",
    use_here: "在這裡使用",
    unpaired: "配對未完成：未及時輸入代碼、代碼錯誤，或有其他裝置要求配對。",
    new_code: "顯示新代碼",
    ended: "已中斷連線。",
    lost: "與電腦的連線已中斷。",
    not_found: "找不到電腦。請確認 Vitral 仍在分享，且兩台裝置連線的是同一個 Wi-Fi。",
    connect_again: "重新連線",
};
