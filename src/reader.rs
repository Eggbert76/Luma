//! What screen readers and other assistive tools are told (UI Automation).
//! Fynvi draws its own controls, so Windows knows nothing about them. After a
//! frame, `update` lists the controls it shows; the providers below answer from
//! that list, on whichever thread Windows asks, and send actions back to the
//! window as messages.
#![allow(non_upper_case_globals)] // Names of the Windows interface.
use super::*;
use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
};
use windows::{
    core::{implement, ComObject, Error, IUnknown, IUnknownImpl, Interface, Result, BOOL},
    Win32::{
        Foundation::{HWND as Handle, LPARAM, WPARAM},
        System::{
            Com::SAFEARRAY,
            Ole::{SafeArrayCreateVector, SafeArrayPutElement},
            Variant::{VARIANT, VT_I4},
        },
        UI::Accessibility::*,
    },
};

/// wParam is the control, lParam one of the two below.
pub const MESSAGE: u32 = WM_APP + 11;
pub const INVOKE: isize = 0;
pub const FOCUS: isize = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Button,
    MenuItem,
    Text,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    /// In window units; the same as the click target.
    pub rect: Box4,
    pub name: String,
    pub kind: Kind,
    pub focused: bool,
}
type Listed = Vec<(i32, Control)>;
#[derive(Clone)]
struct Shared {
    window: isize,
    controls: Arc<Mutex<Listed>>,
}
thread_local! { static READER: RefCell<Option<Shared>> = const { RefCell::new(None) }; }

/// A number that stays with a control while the page scrolls or redraws.
fn identify(controls: Vec<Control>) -> Listed {
    use std::hash::{Hash, Hasher};
    let mut seen = std::collections::HashMap::new();
    controls
        .into_iter()
        .map(|c| {
            let nth = seen.entry(c.name.clone()).or_insert(0);
            *nth += 1;
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            (&c.name, *nth).hash(&mut hash);
            ((hash.finish() as i32 & 0x7fffffff).max(1), c)
        })
        .collect()
}
impl Shared {
    fn listed(&self) -> Listed {
        self.controls.lock().map(|c| c.clone()).unwrap_or_default()
    }
    fn root(&self) -> ComObject<Root> {
        ComObject::new(Root(self.clone()))
    }
    fn item(&self, id: i32) -> ComObject<Item> {
        ComObject::new(Item {
            shared: self.clone(),
            id,
        })
    }
    fn nothing<T>() -> Result<T> {
        // No element, which is an answer and not a failure.
        Err(Error::empty())
    }
}

/// Answer WM_GETOBJECT. `None` leaves the message to Windows.
pub unsafe fn answer(h: HWND, p: usize, l: isize) -> Option<isize> {
    if l as i32 != UiaRootObjectId {
        return None;
    }
    let shared = READER.with(|r| {
        r.borrow_mut()
            .get_or_insert_with(|| Shared {
                window: h as isize,
                controls: Default::default(),
            })
            .clone()
    });
    let root: IRawElementProviderSimple = shared.root().to_interface();
    Some(UiaReturnRawElementProvider(Handle(h), WPARAM(p), LPARAM(l), &root).0)
}
/// Whether anything has asked, so that nobody else pays for the list.
pub fn listening() -> bool {
    READER.with(|r| r.borrow().is_some())
}
/// Tell assistive tools what the window shows now.
pub unsafe fn update(controls: Vec<Control>) {
    let Some(shared) = READER.with(|r| r.borrow().clone()) else {
        return;
    };
    let next = identify(controls);
    let Ok(previous) = shared
        .controls
        .lock()
        .map(|mut c| std::mem::replace(&mut *c, next.clone()))
    else {
        return;
    };
    // Windows calls back from these, so the list must not be locked here.
    let ids = |l: &Listed| l.iter().map(|c| c.0).collect::<Vec<_>>();
    if ids(&previous) != ids(&next) {
        let root: IRawElementProviderSimple = shared.root().to_interface();
        let mut id = [UiaAppendRuntimeId as i32, 0];
        let _ = UiaRaiseStructureChangedEvent(
            &root,
            StructureChangeType_ChildrenInvalidated,
            id.as_mut_ptr(),
            2,
        );
    }
    let focus = |l: &Listed| l.iter().find(|c| c.1.focused).map(|c| c.0);
    if let Some(id) = focus(&next).filter(|id| focus(&previous) != Some(*id)) {
        let item: IRawElementProviderSimple = shared.item(id).to_interface();
        let _ = UiaRaiseAutomationEvent(&item, UIA_AutomationFocusChangedEventId);
    }
}
/// The control an action message names, if it is still there.
pub fn target(id: usize) -> Option<Box4> {
    let shared = READER.with(|r| r.borrow().clone())?;
    let listed = shared.listed();
    listed.iter().find(|c| c.0 == id as i32).map(|c| c.1.rect)
}

unsafe fn on_screen(window: isize, [x, y, w, h]: Box4) -> UiaRect {
    let mut p = POINT::default();
    ClientToScreen(window as HWND, &mut p);
    UiaRect {
        left: (p.x + scale::px(x)) as f64,
        top: (p.y + scale::px(y)) as f64,
        width: scale::px(w) as f64,
        height: scale::px(h) as f64,
    }
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot
)]
struct Root(Shared);
impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        Shared::nothing()
    }
    fn GetPropertyValue(&self, _: UIA_PROPERTY_ID) -> Result<VARIANT> {
        // Windows knows the window's name and role.
        Ok(VARIANT::default())
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(Handle(self.0.window as _)) }
    }
}
impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let listed = self.0.listed();
        let child = match direction {
            NavigateDirection_FirstChild => listed.first(),
            NavigateDirection_LastChild => listed.last(),
            _ => None,
        };
        child.map_or_else(Shared::nothing, |c| Ok(self.0.item(c.0).to_interface()))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let mut r = RECT::default();
        unsafe {
            scale::client(self.0.window as HWND, &mut r);
            Ok(on_screen(self.0.window, [0, 0, r.right, r.bottom]))
        }
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.0.root().to_interface())
    }
}
impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let holds =
            |r: UiaRect| x >= r.left && y >= r.top && x < r.left + r.width && y < r.top + r.height;
        let listed = self.0.listed();
        // Later controls lie on top, such as the buttons on a card.
        let found = listed
            .iter()
            .rev()
            .find(|c| holds(unsafe { on_screen(self.0.window, c.1.rect) }));
        found.map_or_else(Shared::nothing, |c| Ok(self.0.item(c.0).to_interface()))
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let listed = self.0.listed();
        listed
            .iter()
            .find(|c| c.1.focused)
            .map_or_else(Shared::nothing, |c| Ok(self.0.item(c.0).to_interface()))
    }
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IInvokeProvider
)]
struct Item {
    shared: Shared,
    id: i32,
}
impl Item {
    fn control(&self) -> Result<Control> {
        let listed = self.shared.listed();
        let found = listed.into_iter().find(|c| c.0 == self.id);
        found.map(|c| c.1).ok_or_else(|| {
            Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
        })
    }
    fn send(&self, what: isize) -> Result<()> {
        self.control()?;
        unsafe { PostMessageW(self.shared.window as HWND, MESSAGE, self.id as usize, what) };
        Ok(())
    }
}
impl IRawElementProviderSimple_Impl for Item_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if pattern == UIA_InvokePatternId && self.control()?.kind != Kind::Text {
            return self.to_interface::<IInvokeProvider>().cast();
        }
        Shared::nothing()
    }
    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let c = self.control()?;
        let flag = |on: bool| VARIANT::from(BOOL::from(on).as_bool());
        Ok(match property {
            UIA_NamePropertyId => c.name.as_str().into(),
            UIA_ControlTypePropertyId => match c.kind {
                Kind::Button => UIA_ButtonControlTypeId,
                Kind::MenuItem => UIA_MenuItemControlTypeId,
                Kind::Text => UIA_TextControlTypeId,
            }
            .0
            .into(),
            UIA_IsKeyboardFocusablePropertyId => flag(c.kind != Kind::Text),
            UIA_HasKeyboardFocusPropertyId => flag(c.focused),
            UIA_IsEnabledPropertyId
            | UIA_IsControlElementPropertyId
            | UIA_IsContentElementPropertyId => flag(true),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Shared::nothing()
    }
}
impl IRawElementProviderFragment_Impl for Item_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if direction == NavigateDirection_Parent {
            return Ok(self.shared.root().to_interface());
        }
        let listed = self.shared.listed();
        let at = listed.iter().position(|c| c.0 == self.id);
        let next = match direction {
            NavigateDirection_NextSibling => at.and_then(|i| listed.get(i + 1)),
            NavigateDirection_PreviousSibling => {
                at.and_then(|i| i.checked_sub(1)).map(|i| &listed[i])
            }
            _ => None,
        };
        next.map_or_else(Shared::nothing, |c| {
            Ok(self.shared.item(c.0).to_interface())
        })
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let ids = SafeArrayCreateVector(VT_I4, 0, 2);
            for (i, v) in [UiaAppendRuntimeId as i32, self.id].iter().enumerate() {
                SafeArrayPutElement(ids, &(i as i32), (v as *const i32).cast())?;
            }
            Ok(ids)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let c = self.control()?;
        Ok(unsafe { on_screen(self.shared.window, c.rect) })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        self.send(FOCUS)
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.shared.root().to_interface())
    }
}
impl IInvokeProvider_Impl for Item_Impl {
    fn Invoke(&self) -> Result<()> {
        self.send(INVOKE)
    }
}

impl Ui {
    /// Everything on screen that can be used or must be read out, in Tab order.
    pub unsafe fn described(&self, width: i32, height: i32) -> Vec<Control> {
        if let Some(rows) = self.popup_controls() {
            return rows;
        }
        if self.deck.as_ref().is_some_and(|d| !d.docked) {
            return vec![];
        }
        let mut out = vec![];
        if !self.status.is_empty() {
            out.push(Control {
                rect: [0, height - 40, width, 40],
                name: self.status.clone(),
                kind: Kind::Text,
                focused: false,
            });
        }
        for rect in self.focus_order(width, height) {
            let hit = self.hits.iter().rev().find(|(r, _)| *r == rect);
            let name = hit.map_or_else(String::new, |(_, a)| self.act_name(a));
            if !name.is_empty() {
                out.push(Control {
                    rect,
                    name,
                    kind: Kind::Button,
                    focused: self.key_focus == Some(rect),
                });
            }
        }
        out
    }
    /// Do what a screen reader asked for. The control may have gone by now.
    pub unsafe fn assisted(&mut self, id: usize, what: isize) {
        let Some(r) = target(id) else { return };
        if self.hub.ctx.popup.is_some() {
            let at = (r[0] + r[2] / 2, r[1] + r[3] / 2);
            let message = if what == INVOKE {
                WM_LBUTTONUP
            } else {
                WM_MOUSEMOVE
            };
            self.popup_input(message, 0, at);
            return;
        }
        self.key_focus = Some(r);
        if what == INVOKE {
            self.activate_focus();
        }
    }
}

#[test]
fn a_control_keeps_its_number() {
    let c = |name: &str, y| Control {
        rect: [0, y, 10, 10],
        name: name.into(),
        kind: Kind::Button,
        focused: false,
    };
    let before = identify(vec![c("Play", 0), c("Play", 20), c("Back", 40)]);
    let after = identify(vec![c("Play", 7), c("Play", 27), c("Back", 47)]);
    let ids = |l: &Listed| l.iter().map(|c| c.0).collect::<Vec<_>>();
    assert_eq!(ids(&before), ids(&after));
    assert_ne!(before[0].0, before[1].0);
}

/// Ask through Windows, as a screen reader does: find a button, read where it
/// is, and press it.
#[test]
fn a_screen_reader_finds_and_presses_a_button() {
    use windows::Win32::System::Com::*;
    unsafe extern "system" fn proc(h: HWND, m: u32, p: usize, l: isize) -> isize {
        if m == WM_GETOBJECT {
            if let Some(answer) = answer(h, p, l) {
                return answer;
            }
        }
        DefWindowProcW(h, m, p, l)
    }
    // Wine's version of UI Automation is incomplete.
    if std::env::var_os("WINEPREFIX").is_some() {
        return;
    }
    unsafe {
        let name = w("FynviReaderCheck");
        let inst = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            hInstance: inst,
            lpszClassName: name.as_ptr(),
            lpfnWndProc: Some(proc),
            ..Default::default()
        });
        let h = CreateWindowExW(
            WS_EX_NOACTIVATE,
            name.as_ptr(),
            null(),
            WS_POPUP | WS_VISIBLE,
            40,
            30,
            300,
            200,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        READER.with(|r| {
            *r.borrow_mut() = Some(Shared {
                window: h as isize,
                controls: Default::default(),
            })
        });
        let button = |name: &str, x, focused| Control {
            rect: [x, 20, 80, 30],
            name: name.into(),
            kind: Kind::Button,
            focused,
        };
        update(vec![
            button("Play", 10, false),
            button("Favourite", 110, true),
        ]);
        let window = h as isize;
        let client = std::thread::spawn(move || {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let found = (|| -> Result<_> {
                let uia: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
                let root = uia.ElementFromHandle(Handle(window as _))?;
                let all = root.FindAll(TreeScope_Children, &uia.CreateTrueCondition()?)?;
                let mut seen = vec![];
                for i in 0..all.Length()? {
                    let e = all.GetElement(i)?;
                    let at = e.CurrentBoundingRectangle()?;
                    seen.push((
                        e.CurrentName()?.to_string(),
                        e.CurrentControlType()?,
                        (at.left, at.top),
                        e.CurrentHasKeyboardFocus()?.as_bool(),
                    ));
                    if seen.len() == 1 {
                        e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                            .Invoke()?;
                    }
                }
                Ok(seen)
            })();
            PostMessageW(window as HWND, WM_APP, 0, 0);
            found
        });
        let (mut m, mut pressed) = (MSG::default(), None);
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 && m.message != WM_APP {
            if m.message == MESSAGE && m.lParam == INVOKE {
                pressed = target(m.wParam);
            }
            DispatchMessageW(&m);
        }
        let button = UIA_ButtonControlTypeId;
        assert_eq!(
            client.join().unwrap().unwrap(),
            vec![
                ("Play".to_owned(), button, (50, 50), false),
                ("Favourite".to_owned(), button, (150, 50), true),
            ]
        );
        assert_eq!(pressed, Some([10, 20, 80, 30]));
        DestroyWindow(h);
        READER.with(|r| r.borrow_mut().take());
    }
}
