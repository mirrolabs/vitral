// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in Simplified Chinese.

use super::Texts;

pub const ZH_HANS: Texts = Texts {
    waiting: "正在连接…",
    code_hint: "请在电脑上输入此代码",
    disconnected: "正在重新连接…",
    unreached: "正在重新连接…",
    network_refused: "此浏览器不允许该页面访问你网络中的设备。请用下方按钮打开电脑自己的页面，\
                      无需任何权限；或在此处允许：点击地址左侧的图标，然后依次选择“网站设置”\
                      “本地网络访问”“允许”。页面随后会自动连接。",
    network_refused_phone: "此浏览器不允许该页面访问你网络中的设备。请用下方按钮打开电脑自己的\
                            页面，无需任何权限；或在此处允许：打开浏览器菜单 (⋮)，依次选择\
                            “设置”“网站设置”“本地网络访问”，然后允许此网站。页面随后会自动\
                            连接。",
    network_ask: "浏览器正在询问是否允许此页面访问你网络中的设备：点按“允许”，页面就会自动连接。\
                  如果没有出现询问，请打开电脑的页面。",
    open_computer: "打开电脑的页面",
    failed: "连接失败",
    scan: "扫描电脑上显示的二维码即可连接。",
    stopped: "电脑已停止共享屏幕。",
    preparing: "正在准备…",
    replaced: "另一台设备已接管此屏幕。",
    take_back: "重新接管",
    replaced_by_tab: "Vitral 已在此浏览器的另一个标签页中打开。",
    use_here: "在此使用",
    unpaired: "配对未完成：代码未及时输入或输入错误，或者有其他设备请求配对。",
    new_code: "显示新代码",
    ended: "已断开连接。",
    lost: "与电脑的连接已中断。",
    not_found: "找不到电脑。请确认 Vitral 仍在共享，并且两台设备连接的是同一个 Wi-Fi。",
    connect_again: "重新连接",
};
