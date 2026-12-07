//! Isi halaman Work items sebagai List; diisi kartu F2.4 sampai F2.7.

use gpui_kit::*;

use crate::theme::Palette;
use crate::workspace::Workspace;

pub fn page(_workspace: &Workspace, _palette: &Palette, _cx: &mut Context<Workspace>) -> AnyElement {
    div().id("page-items").flex_1().min_h(px(0.0)).test_support().into_any_element()
}
