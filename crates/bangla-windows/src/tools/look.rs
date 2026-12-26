//! How the window looks: like the other programs of Windows 11. The controls are
//! those of Windows, with everything they do for the keyboard and for screen
//! readers. Only the painting is done here.

use super::*;
use crate::draw::{inset, Canvas, Color, RADIUS};
use crate::theme::{self, colorref, Theme};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

/// The corner between the frame of the window and its content.
pub(super) const CORNER: i32 = 8;
/// The part of the date that opens the month.
const DATE_BUTTON: i32 = 34;
/// Around the text in a text box.
pub(super) const INSET: i32 = 10;

/// What the window itself paints around and behind its controls.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    /// A box for typing, with a line below it that shows the focus.
    Input,
    Card,
    /// Choices side by side.
    Choices,
}

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub id: i32,
    pub kind: Kind,
    pub at: RECT,
}

/// A character of Segoe Fluent Icons, or of the older Segoe MDL2 Assets.
fn icon_of(button: i32) -> Option<&'static str> {
    Some(match button {
        id::BIJOY_COPY | id::BANGLISH_COPY | id::FIX_COPY | id::DIGITS_COPY => COPY,
        id::BIJOY_SWAP => "\u{E8AB}",
        id::BIJOY_CLEAR | id::BANGLISH_CLEAR | id::FIX_CLEAR => "\u{E74D}",
        id::FIX_APPLY => "\u{E73E}",
        id::TODAY => "\u{E8D1}",
        _ if copies_result(button) => COPY,
        _ => return None,
    })
}

const COPY: &str = "\u{E8C8}";
const TICK: &str = "\u{E73E}";
const CALENDAR: &str = "\u{E787}";
/// In the order of the pages.
const PAGE_ICONS: [&str; 5] = ["\u{E8AB}", "\u{E8C1}", "\u{E90F}", "\u{E8EF}", CALENDAR];

/// The one that most people want on its page.
fn is_main(button: i32) -> bool {
    [id::BIJOY_COPY, id::BANGLISH_COPY, id::FIX_APPLY].contains(&button)
}

fn is_choice(button: i32) -> bool {
    [id::TO_UNICODE, id::TO_BIJOY, id::NEWER, id::OLDER, id::LOKKHO, id::LAKH].contains(&button)
}

/// The small button beside a result. It shows a picture only.
pub(super) fn copies_result(button: i32) -> bool {
    [id::NUMBER_RESULTS, id::DATE_RESULTS].iter().any(|&f| (f..f + 12).contains(&button) && (button - f) % 3 == 2)
}

fn is_in_card(control: i32) -> bool {
    [id::NUMBER_RESULTS, id::DATE_RESULTS].iter().any(|&f| (f..f + 12).contains(&control))
        || [id::BIJOY_OUT, id::BANGLISH_OUT, id::FIX_LIST].contains(&control)
}

fn text_of(window: HWND) -> String {
    let mut text = [0u16; 128];
    let n = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..n as usize])
}

fn client(window: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { GetClientRect(window, &mut r) };
    r
}

/// The user goes through the window with the keyboard.
fn shows_focus(window: HWND) -> bool {
    unsafe { SendMessageW(window, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0 }
}

impl Ui {
    /// Take over the painting of the controls that do not offer it.
    pub(super) fn dress(&self) {
        for (id, paint) in [
            (id::NAV, on_nav as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT),
            (id::FIX_LIST, on_list),
            (id::DATE, on_date),
            (id::BIJOY_IN, on_text),
            (id::BANGLISH_IN, on_text),
            (id::FIX_TEXT, on_text),
            (id::DIGITS, on_text),
        ] {
            unsafe { SetWindowSubclass(self.control(id), Some(paint), 1, 0) };
        }
        self.take_theme(Theme::now());
    }

    /// The colours have changed, or are needed for the first time.
    pub(super) fn take_theme(&self, theme: Theme) {
        self.theme.set(theme);
        self.dress_frame();
        for id in
            [id::BIJOY_IN, id::BIJOY_OUT, id::BANGLISH_IN, id::BANGLISH_OUT, id::FIX_TEXT, id::DIGITS, id::FIX_LIST]
        {
            theme::dress_control(self.control(id), &theme);
        }
        theme::dress_control(self.tips, &theme);
        for message in [LVM_SETBKCOLOR, LVM_SETTEXTBKCOLOR] {
            self.send(id::FIX_LIST, message, 0, colorref(theme.card) as LPARAM);
        }
        self.send(id::FIX_LIST, LVM_SETTEXTCOLOR, 0, colorref(theme.text) as LPARAM);
        self.repaint();
    }

    /// The frame of the window reaches below the list of pages.
    pub(super) fn dress_frame(&self) {
        let left = self.pane.get() + self.px(CORNER);
        self.see_through.set(theme::dress_window(self.window, &self.theme.get(), left));
    }

    pub(super) fn repaint(&self) {
        let everything = RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN;
        unsafe { RedrawWindow(self.window, null(), null_mut(), everything) };
    }

    /// The list has no other way to say how high the rows are and where their text
    /// begins than a picture in front of them. It is never painted.
    pub(super) fn space_rows(&self) {
        unsafe {
            let spacer = ImageList_Create(self.px(22), self.px(30), ILC_COLOR32, 0, 0);
            let old = self.send(id::FIX_LIST, LVM_SETIMAGELIST, LVSIL_SMALL as usize, spacer);
            if old != 0 {
                ImageList_Destroy(old);
            }
        }
    }

    // ---- the window ----

    pub(super) fn paint(&self) {
        let mut ps = PAINTSTRUCT::default();
        unsafe {
            let dc = BeginPaint(self.window, &mut ps);
            if ps.rcPaint.right > ps.rcPaint.left && ps.rcPaint.bottom > ps.rcPaint.top {
                self.picture(ps.rcPaint).show(dc);
            }
            EndPaint(self.window, &ps);
        }
    }

    fn picture(&self, part: RECT) -> Canvas {
        let theme = self.theme.get();
        let inside = client(self.window);
        let mut canvas = Canvas::new(part);
        if !self.see_through.get() {
            canvas.fill(inside, 0, theme.base);
        }
        // Only its upper left corner is in the window.
        let corner = self.px(CORNER);
        let layer =
            RECT { left: self.pane.get(), top: 0, right: inside.right + corner, bottom: inside.bottom + corner };
        canvas.fill(layer, corner, theme.layer);
        canvas.outline(layer, corner, 1, theme.border);
        if let Some(r) = self.heading.get() {
            canvas.text(self.fonts.get().title, HEADINGS[self.page.get()], r, theme.text, DT_LEFT);
        }
        let radius = self.px(RADIUS);
        for frame in self.frames.borrow().iter() {
            let focused = self.has_focus(frame.id);
            match frame.kind {
                Kind::Input => {
                    canvas.fill(frame.at, radius, self.input_color(frame.id));
                    canvas.outline(frame.at, radius, 1, theme.control_border);
                    let (thickness, color) = if focused { (self.px(2), theme.accent) } else { (1, theme.input_line) };
                    canvas.underline(frame.at, radius, thickness, color);
                }
                Kind::Card => {
                    canvas.fill(frame.at, radius, theme.card);
                    canvas.outline(frame.at, radius, 1, theme.border);
                    if focused {
                        canvas.underline(frame.at, radius, self.px(2), theme.accent);
                    }
                }
                Kind::Choices => {
                    canvas.fill(frame.at, radius + self.px(1), theme.faint_on(theme.layer));
                    canvas.outline(frame.at, radius + self.px(1), 1, theme.border);
                }
            }
        }
        canvas
    }

    fn has_focus(&self, id: i32) -> bool {
        unsafe { GetFocus() == self.control(id) }
    }

    fn input_color(&self, id: i32) -> Color {
        let theme = self.theme.get();
        if self.has_focus(id) {
            theme.input_focused
        } else {
            theme.input
        }
    }

    /// A text box got the focus or lost it.
    pub(super) fn focus_moved(&self, id: i32) {
        if let Some(frame) = self.frames.borrow().iter().find(|f| f.id == id) {
            unsafe {
                InvalidateRect(self.window, &frame.at, 0);
                InvalidateRect(self.control(id), null(), 1);
            }
        }
    }

    /// The text box whose frame is there, but not the box itself.
    pub(super) fn box_around(&self, at: POINT) -> Option<i32> {
        let frames = self.frames.borrow();
        let inputs = frames.iter().filter(|f| f.kind == Kind::Input);
        inputs.into_iter().find(|f| unsafe { PtInRect(&f.at, at) } != 0).map(|f| f.id)
    }

    /// The colours of labels and text boxes.
    pub(super) fn color(&self, dc: HDC, control: HWND) -> HBRUSH {
        let theme = self.theme.get();
        let id = unsafe { GetDlgCtrlID(control) };
        let is_box = layout::class_of(control) == "edit";
        let back = if is_in_card(id) {
            theme.card
        } else if is_box {
            self.input_color(id)
        } else {
            theme.layer
        };
        // Reasons why there is no result are not a result.
        let no_result = is_in_card(id) && copies_result(id + 1) && self.idle.borrow().contains(&(id + 1));
        let is_label = [id::NUMBER_LABEL, id::DATE_LABEL].contains(&id) || SAID.contains(&id);
        let text = if is_box && !no_result || is_label { theme.text } else { theme.soft };
        unsafe {
            SetTextColor(dc, colorref(text));
            SetBkColor(dc, colorref(back));
            // This brush takes its colour from the device context.
            SetDCBrushColor(dc, colorref(back));
            GetStockObject(DC_BRUSH)
        }
    }

    // ---- the list of pages ----

    /// What the list of pages itself lies on. Black is see-through where the frame is.
    pub(super) fn nav_brush(&self, dc: HDC) -> HBRUSH {
        unsafe {
            if self.see_through.get() {
                return GetStockObject(BLACK_BRUSH);
            }
            SetDCBrushColor(dc, colorref(self.theme.get().base));
            GetStockObject(DC_BRUSH)
        }
    }

    pub(super) fn paint_page_name(&self, item: &DRAWITEMSTRUCT) {
        let Some(name) = HEADINGS.get(item.itemID as usize).and(PAGES.get(item.itemID as usize)) else { return };
        let (theme, fonts) = (self.theme.get(), self.fonts.get());
        let mut canvas = Canvas::new(item.rcItem);
        if !self.see_through.get() {
            canvas.fill(item.rcItem, 0, theme.base);
        }
        let row = inset(item.rcItem, self.px(4), self.px(2));
        let chosen = item.itemState & ODS_SELECTED != 0;
        let hot = self.hot.get() == Some(item.itemID as usize);
        let mut color = theme.text;
        if chosen {
            canvas.fill(row, self.px(RADIUS), theme.chosen);
            color = theme.on_chosen;
            let pill = inset(RECT { right: row.left + self.px(3), ..row }, 0, self.px(10));
            canvas.fill(pill, self.px(3) / 2, theme.accent);
        } else if hot {
            canvas.hint(row, self.px(RADIUS), &theme);
        }
        let icon = RECT { right: row.left + self.px(40), ..row };
        canvas.ink(fonts.icons, PAGE_ICONS[item.itemID as usize], icon, color, DT_CENTER);
        if !self.is_narrow() {
            canvas.ink(fonts.smooth, name, RECT { left: icon.right, ..row }, color, DT_LEFT);
        }
        if item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0 {
            canvas.outline(row, self.px(RADIUS), self.px(2), theme.text);
        }
        canvas.show(item.hDC);
    }

    fn heat(&self, item: Option<usize>) {
        let old = self.hot.replace(item);
        if old == item {
            return;
        }
        for item in [old, item].into_iter().flatten() {
            let mut r = RECT::default();
            self.send(id::NAV, LB_GETITEMRECT, item, &raw mut r as LPARAM);
            unsafe { InvalidateRect(self.control(id::NAV), &r, 0) };
        }
    }

    // ---- buttons ----

    pub(super) fn paint_button(&self, draw: &NMCUSTOMDRAW) -> LRESULT {
        if draw.dwDrawStage != CDDS_PREPAINT {
            return CDRF_DODEFAULT as LRESULT;
        }
        let (theme, fonts) = (self.theme.get(), self.fonts.get());
        let (window, id) = (draw.hdr.hwndFrom, draw.hdr.idFrom as i32);
        let state = |flag| draw.uItemState & flag != 0;
        let (disabled, pressed, hot) = (state(CDIS_DISABLED), state(CDIS_SELECTED), state(CDIS_HOT));
        let all = client(window);
        let radius = self.px(RADIUS);
        let mut canvas = Canvas::new(all);
        let mut color = if disabled { theme.disabled } else { theme.text };
        let mut ring = theme.text;
        let mut font = fonts.plain;
        let raised = |canvas: &mut Canvas, fill: Color| {
            canvas.fill(all, radius, fill);
            canvas.outline(all, radius, 1, theme.control_border);
            canvas.underline(all, radius, 1, theme.control_line);
        };
        if is_choice(id) {
            canvas.fill(all, 0, theme.faint_on(theme.layer));
            if self.is_checked(id) {
                if theme.contrast {
                    canvas.fill(all, radius, theme.chosen);
                    color = theme.on_chosen;
                } else {
                    raised(&mut canvas, theme.control);
                    let half = self.px(8);
                    let middle = all.right / 2;
                    let bottom = all.bottom - self.px(1);
                    let pill = RECT { left: middle - half, top: bottom - self.px(3), right: middle + half, bottom };
                    canvas.fill(pill, self.px(3) / 2, theme.accent);
                }
            } else {
                if hot || pressed {
                    canvas.hint(all, radius, &theme);
                } else {
                    color = theme.soft;
                }
            }
            if [id::LOKKHO, id::LAKH].contains(&id) {
                font = fonts.text;
            }
        } else if copies_result(id) {
            canvas.fill(all, 0, theme.card);
            if (hot || pressed) && !disabled {
                canvas.fill(all, radius, theme.chosen);
                color = theme.on_chosen;
            }
        } else {
            canvas.fill(all, 0, theme.layer);
            if is_main(id) && !disabled {
                let fill = match (pressed, hot) {
                    (true, _) => theme.accent_pressed,
                    (_, true) => theme.accent_hover,
                    _ => theme.accent,
                };
                canvas.fill(all, radius, fill);
                color = theme.on_accent;
            } else {
                ring = theme.on_control;
                if !disabled {
                    color = theme.on_control;
                }
                raised(
                    &mut canvas,
                    match (pressed || disabled, hot) {
                        (true, _) => theme.control_pressed,
                        (_, true) => theme.control_hover,
                        _ => theme.control,
                    },
                );
            }
        }
        let keys = unsafe { SendMessageW(window, WM_QUERYUISTATE, 0, 0) as u32 };
        let prefix = if keys & UISF_HIDEACCEL != 0 { DT_HIDEPREFIX } else { 0 };
        match icon_of(id) {
            Some(icon) if copies_result(id) => canvas.text(fonts.icons, icon, all, color, DT_CENTER),
            Some(icon) => {
                let (space, picture) = (self.px(12), self.px(16));
                let left = RECT { left: space, right: space + picture, ..all };
                canvas.text(fonts.icons, icon, left, color, DT_CENTER | DT_NOCLIP);
                let rest = RECT { left: left.right + self.px(8), right: all.right - self.px(4), ..all };
                canvas.label(font, &text_of(window), rest, color, DT_LEFT | prefix);
            }
            None => canvas.label(font, &text_of(window), all, color, DT_CENTER | prefix),
        }
        if state(CDIS_FOCUS) && shows_focus(window) {
            canvas.outline(all, radius, self.px(2), ring);
            if is_main(id) {
                canvas.outline(inset(all, self.px(2), self.px(2)), radius, 1, theme.layer);
            }
        }
        canvas.show(draw.hdc);
        CDRF_SKIPDEFAULT as LRESULT
    }

    /// How wide the picture of a button and the space around its text are.
    pub(super) fn button_extra(&self, button: i32) -> i32 {
        self.px(if icon_of(button).is_some() { 12 + 16 + 8 + 14 } else { 32 })
    }

    // ---- the list of changes ----

    pub(super) fn paint_list(&self, draw: &NMLVCUSTOMDRAW) -> LRESULT {
        match draw.nmcd.dwDrawStage {
            CDDS_PREPAINT if draw.dwItemType == LVCDI_GROUP => {
                self.paint_group(draw.nmcd.hdc, draw.nmcd.dwItemSpec);
                CDRF_SKIPDEFAULT as LRESULT
            }
            CDDS_PREPAINT => {
                // Over the lines between the columns, which come with the theme.
                let mut canvas = Canvas::new(client(draw.nmcd.hdr.hwndFrom));
                canvas.fill(canvas.area(), 0, self.theme.get().card);
                canvas.show(draw.nmcd.hdc);
                CDRF_NOTIFYITEMDRAW as LRESULT
            }
            CDDS_ITEMPREPAINT if draw.dwItemType == LVCDI_ITEM => {
                self.paint_row(draw.nmcd.hdc, draw.nmcd.dwItemSpec, draw.nmcd.uItemState & CDIS_HOT != 0);
                CDRF_SKIPDEFAULT as LRESULT
            }
            CDDS_ITEMPREPAINT if draw.dwItemType == LVCDI_GROUP => {
                self.paint_group(draw.nmcd.hdc, draw.nmcd.dwItemSpec);
                CDRF_SKIPDEFAULT as LRESULT
            }
            _ => CDRF_DODEFAULT as LRESULT,
        }
    }

    fn paint_row(&self, dc: HDC, row: usize, hot: bool) {
        let (theme, fonts) = (self.theme.get(), self.fonts.get());
        let list = self.control(id::FIX_LIST);
        let mut all = RECT { left: LVIR_BOUNDS as i32, ..Default::default() };
        self.send(id::FIX_LIST, LVM_GETITEMRECT, row, &raw mut all as LPARAM);
        // And the line below, which belongs to no row.
        let part = RECT { bottom: all.bottom + 1, ..all };
        let mut canvas = Canvas::new(part);
        canvas.fill(part, 0, theme.card);
        let back = inset(all, self.px(3), self.px(1));
        // The state in the message is wrong for lists that always show the selection.
        let has = |state: u32| self.send(id::FIX_LIST, LVM_GETITEMSTATE, row, state as LPARAM) as u32 & state != 0;
        let selected = has(LVIS_SELECTED);
        let mut color = theme.text;
        if selected {
            canvas.fill(back, self.px(RADIUS), theme.chosen);
            color = theme.on_chosen;
        } else if hot {
            canvas.hint(back, self.px(RADIUS), &theme);
        }

        let size = self.px(18);
        let left = all.left + self.px(12);
        let top = (all.top + all.bottom - size) / 2;
        let tick = RECT { left, top, right: left + size, bottom: top + size };
        if self.is_ticked(row) {
            canvas.fill(tick, self.px(RADIUS), theme.accent);
            if theme.contrast {
                canvas.outline(tick, self.px(RADIUS), 1, theme.on_accent);
            }
            canvas.text(fonts.small_icons, TICK, tick, theme.on_accent, DT_CENTER | DT_NOCLIP);
        } else {
            canvas.fill(tick, self.px(RADIUS), theme.input);
            canvas.outline(tick, self.px(RADIUS), 1, theme.input_line);
        }

        for column in 0..5 {
            let mut cell = RECT { left: LVIR_LABEL as i32, top: column, ..Default::default() };
            self.send(id::FIX_LIST, LVM_GETSUBITEMRECT, row, &raw mut cell as LPARAM);
            let mut text = [0u16; 260];
            let mut item = LVITEMW {
                iSubItem: column,
                pszText: text.as_mut_ptr(),
                cchTextMax: text.len() as i32,
                ..Default::default()
            };
            let n = self.send(id::FIX_LIST, LVM_GETITEMTEXTW, row, &raw mut item as LPARAM) as usize;
            let text = String::from_utf16_lossy(&text[..n]);
            let format = if column == 4 { DT_RIGHT } else { DT_LEFT };
            cell.right -= self.px(if column == 4 { 12 } else { 6 });
            cell.left += self.px(6);
            canvas.text(fonts.plain, &text, cell, color, format);
        }
        if has(LVIS_FOCUSED) && unsafe { GetFocus() } == list && shows_focus(list) {
            canvas.outline(back, self.px(RADIUS), self.px(2), theme.text);
        }
        canvas.show(dc);
    }

    fn paint_group(&self, dc: HDC, group: usize) {
        let theme = self.theme.get();
        let mut r = RECT { top: LVGGR_HEADER as i32, ..Default::default() };
        if self.send(id::FIX_LIST, LVM_GETGROUPRECT, group, &raw mut r as LPARAM) == 0 {
            return;
        }
        let mut canvas = Canvas::new(r);
        canvas.fill(r, 0, theme.card);
        let name = GROUPS.get(group).copied().unwrap_or_default();
        let text = RECT { left: r.left + self.px(12), ..r };
        canvas.text(self.fonts.get().strong, name, text, theme.text, DT_LEFT);
        canvas.show(dc);
    }

    fn paint_columns(&self, draw: &NMCUSTOMDRAW) -> LRESULT {
        let theme = self.theme.get();
        let header = draw.hdr.hwndFrom;
        let all = client(header);
        let line = |canvas: &mut Canvas| {
            canvas.fill(all, 0, theme.card);
            canvas.fill(RECT { top: all.bottom - 1, ..all }, 0, theme.border);
        };
        match draw.dwDrawStage {
            CDDS_PREPAINT => {
                let mut canvas = Canvas::new(all);
                line(&mut canvas);
                canvas.show(draw.hdc);
                (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as LRESULT
            }
            // Beside the last column.
            CDDS_POSTPAINT => {
                let mut last = RECT::default();
                unsafe { SendMessageW(header, HDM_GETITEMRECT, COLUMNS.len() - 1, &raw mut last as LPARAM) };
                if last.right < all.right {
                    let mut canvas = Canvas::new(RECT { left: last.right, ..all });
                    line(&mut canvas);
                    canvas.show(draw.hdc);
                }
                CDRF_DODEFAULT as LRESULT
            }
            CDDS_ITEMPREPAINT => {
                let mut canvas = Canvas::new(draw.rc);
                line(&mut canvas);
                let left = self.px(if draw.dwItemSpec == 0 { 12 } else { 6 });
                let right = self.px(if draw.dwItemSpec == 4 { 12 } else { 6 });
                let r = RECT { left: draw.rc.left + left, right: draw.rc.right - right, ..draw.rc };
                let name = COLUMNS.get(draw.dwItemSpec).copied().unwrap_or_default();
                let format = if draw.dwItemSpec == 4 { DT_RIGHT } else { DT_LEFT };
                canvas.text(self.fonts.get().plain, name, r, theme.soft, format);
                canvas.show(draw.hdc);
                CDRF_SKIPDEFAULT as LRESULT
            }
            _ => CDRF_DODEFAULT as LRESULT,
        }
    }

    // ---- the date ----

    /// The control knows which part of the date is being changed and shows it, but
    /// only in black on white. So its picture gets other colours.
    fn paint_date(&self, window: HWND) {
        let theme = self.theme.get();
        let all = client(window);
        let mut canvas = Canvas::new(all);
        canvas.fill(all, 0, if theme.contrast { theme.input } else { 0xFFFF_FFFF });
        unsafe {
            let mut origin = POINT::default();
            OffsetViewportOrgEx(canvas.dc, self.date_shift(), 0, &mut origin);
            DefSubclassProc(window, WM_PAINT, canvas.dc as WPARAM, 0);
            SetViewportOrgEx(canvas.dc, origin.x, origin.y, null_mut());
        }
        let button = RECT { left: all.right - self.px(DATE_BUTTON), ..all };
        let focused = unsafe { GetFocus() } == window;
        let (paper, text) = (if focused { theme.input_focused } else { theme.input }, theme.text);
        // The control has an edge of its own, which is not wanted.
        let edge = self.px(3);
        let left = self.date_shift() + self.px(2);
        let width = all.right;
        let is_inside = |x: i32, y: i32| x >= left && x < button.left && y >= edge && y < all.bottom - edge;
        let at = |i: usize| (i as i32 % width, i as i32 / width);
        // The part being changed: a box of the only colour there is.
        let marked = canvas.pixels().iter().enumerate().filter(|(_, p)| is_colorful(**p)).map(|(i, _)| at(i));
        let marked = marked.filter(|&(x, y)| is_inside(x, y)).fold(None, |r: Option<RECT>, (x, y)| {
            let r = r.unwrap_or(RECT { left: x, top: y, right: x, bottom: y });
            Some(RECT { left: r.left.min(x), top: r.top.min(y), right: r.right.max(x), bottom: r.bottom.max(y) })
        });
        let is_marked = |x, y| marked.is_some_and(|r| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom);
        let highlight = lightness(theme::system_color(COLOR_HIGHLIGHT));
        for (i, pixel) in canvas.pixels().iter_mut().enumerate() {
            let (x, y) = at(i);
            *pixel = if !is_inside(x, y) {
                paper
            } else if theme.contrast {
                // It has the right colours already.
                *pixel | 0xFF00_0000
            } else if is_marked(x, y) {
                // White on the highlight
                let white = (lightness(*pixel) - highlight).max(0) * 100 / (255 - highlight).max(1);
                theme::blend(theme.on_accent, theme.accent, white as u32)
            } else {
                theme::blend(paper, text, (lightness(*pixel) * 100 / 255) as u32)
            };
        }
        canvas.text(self.fonts.get().icons, CALENDAR, button, theme.soft, DT_CENTER);
        let radius = self.px(RADIUS);
        canvas.outline(all, radius, 1, theme.control_border);
        let (thickness, color) = if focused { (self.px(2), theme.accent) } else { (1, theme.input_line) };
        canvas.underline(all, radius, thickness, color);
        canvas.corners(all, radius, theme.layer);
        let mut ps = PAINTSTRUCT::default();
        unsafe {
            // The control says what has changed, but not where that is painted here.
            InvalidateRect(window, null(), 0);
            let dc = BeginPaint(window, &mut ps);
            canvas.show(dc);
            EndPaint(window, &ps);
        }
    }

    /// The control puts the date closer to the edge than the other boxes do.
    fn date_shift(&self) -> i32 {
        self.px(INSET - 2)
    }

    /// The month below the date. It has no dark theme, but takes colours without one.
    pub(super) fn dress_month(&self) {
        let theme = self.theme.get();
        if !theme.dark || theme.contrast {
            return;
        }
        let month = self.send(id::DATE, DTM_GETMONTHCAL, 0, 0) as HWND;
        unsafe {
            SetWindowTheme(month, w!(""), w!(""));
            for (part, color) in [
                (MCSC_BACKGROUND, theme.popup),
                (MCSC_MONTHBK, theme.popup),
                // The names of the weekdays have this colour too.
                (MCSC_TITLEBK, theme.accent),
                (MCSC_TEXT, theme.text),
                (MCSC_TITLETEXT, theme.on_accent),
                (MCSC_TRAILINGTEXT, theme.disabled),
            ] {
                SendMessageW(month, MCM_SETCOLOR, part as usize, colorref(color) as LPARAM);
            }
            // Without the theme it takes another size.
            let mut r = RECT::default();
            SendMessageW(month, MCM_GETMINREQRECT, 0, &raw mut r as LPARAM);
            let (width, height) = (r.right - r.left, r.bottom - r.top);
            let around = GetParent(month);
            let (mut outer, inner) = (RECT::default(), client(around));
            GetWindowRect(around, &mut outer);
            let extra = (outer.right - outer.left - inner.right, outer.bottom - outer.top - inner.bottom);
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(month, null_mut(), 0, 0, width, height, flags);
            SetWindowPos(around, null_mut(), 0, 0, width + extra.0, height + extra.1, flags | SWP_NOMOVE);
        }
    }
}

fn channels(color: Color) -> [i32; 3] {
    [16, 8, 0].map(|shift| (color >> shift & 0xFF) as i32)
}

/// 0 to 255.
fn lightness(color: Color) -> i32 {
    channels(color).iter().sum::<i32>() / 3
}

fn is_colorful(color: Color) -> bool {
    let [r, g, b] = channels(color);
    r.max(g).max(b) - r.min(g).min(b) > 60
}

/// The state of the window that a message to one of its controls belongs to.
fn present() -> Option<Rc<Ui>> {
    UI.with_borrow(Clone::clone)
}

unsafe extern "system" fn on_nav(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    number: usize,
    _: usize,
) -> LRESULT {
    match message {
        WM_MOUSEMOVE => {
            if let Some(ui) = present() {
                let item = SendMessageW(window, LB_ITEMFROMPOINT, 0, lparam) as u32;
                // The upper half says that the mouse is beside the items.
                ui.heat((item >> 16 == 0).then_some(item as usize));
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
            }
        }
        WM_MOUSELEAVE => {
            if let Some(ui) = present() {
                ui.heat(None);
            }
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(window, Some(on_nav), number);
        }
        _ => {}
    }
    DefSubclassProc(window, message, wparam, lparam)
}

/// The painted boxes of the list are larger than those it knows about. So a click
/// anywhere before the text counts as one in the middle of its box, which is
/// halfway to the spacer. `None` if that is out of sight.
pub(super) fn on_box(list: HWND, at: LPARAM) -> Option<LPARAM> {
    let (x, y) = (at as i16 as i32, (at >> 16) as i16 as i32);
    let mut spacer = RECT { left: LVIR_ICON as i32, ..Default::default() };
    let known = unsafe {
        let row = SendMessageW(list, LVM_GETTOPINDEX, 0, 0).max(0) as usize;
        SendMessageW(list, LVM_GETITEMRECT, row, &raw mut spacer as LPARAM) != 0
    };
    if !known || !(0..spacer.right).contains(&x) {
        return Some(at);
    }
    // Scrolled to the right, the spacer is not where the box ends.
    let scrolled = unsafe { GetScrollPos(list, SB_HORZ) };
    let middle = (spacer.left + scrolled) / 2 - scrolled;
    (middle >= 0).then_some((y << 16 | middle) as LPARAM)
}

unsafe extern "system" fn on_list(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    number: usize,
    _: usize,
) -> LRESULT {
    match message {
        WM_NOTIFY if (*(lparam as *const NMHDR)).code == NM_CUSTOMDRAW => {
            // The tips for texts that are cut off ask the list too.
            let header = SendMessageW(window, LVM_GETHEADER, 0, 0) as HWND;
            if let Some(ui) = present().filter(|_| (*(lparam as *const NMHDR)).hwndFrom == header) {
                return ui.paint_columns(&*(lparam as *const NMCUSTOMDRAW));
            }
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if let Some(at) = on_box(window, lparam) {
                return DefSubclassProc(window, message, wparam, at);
            }
            if let Some(ui) = present() {
                let at = POINT { x: lparam as i16 as i32, y: (lparam >> 16) as i16 as i32 };
                let mut hit = LVHITTESTINFO { pt: at, ..Default::default() };
                SetFocus(window);
                if let Ok(row) = usize::try_from(SendMessageW(window, LVM_HITTEST, 0, &raw mut hit as LPARAM)) {
                    ui.tick(row, !ui.is_ticked(row));
                }
            }
            return 0;
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(window, Some(on_list), number);
        }
        _ => {}
    }
    DefSubclassProc(window, message, wparam, lparam)
}

unsafe extern "system" fn on_date(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    number: usize,
    _: usize,
) -> LRESULT {
    match message {
        WM_PAINT if wparam == 0 => {
            if let Some(ui) = present() {
                ui.paint_date(window);
                return 0;
            }
        }
        WM_ERASEBKGND => return 1,
        // The date is painted a little to the right of where the control has it.
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if let Some(ui) = present() {
                let (x, y) = (lparam as i16 as i32, (lparam >> 16) as i16 as i32);
                if x < client(window).right - ui.px(DATE_BUTTON) {
                    let x = (x - ui.date_shift()).max(0);
                    return DefSubclassProc(window, message, wparam, (y << 16 | x) as LPARAM);
                }
            }
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(window, Some(on_date), number);
        }
        _ => {}
    }
    DefSubclassProc(window, message, wparam, lparam)
}

unsafe extern "system" fn on_text(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    number: usize,
    _: usize,
) -> LRESULT {
    match message {
        WM_PASTE => {
            if let Some(ui) = present() {
                let mut result = 0;
                ui.change_long_text(GetDlgCtrlID(window), true, || {
                    result = DefSubclassProc(window, message, wparam, lparam);
                });
                return result;
            }
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(window, Some(on_text), number);
        }
        _ => {}
    }
    DefSubclassProc(window, message, wparam, lparam)
}
