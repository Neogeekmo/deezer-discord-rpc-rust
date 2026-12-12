// Windows-specific restrictions that must be installed before loading the first remote document.
use std::rc::Rc;

use tao::event_loop::EventLoopProxy;
use webview2_com::{
    LaunchingExternalUriSchemeEventHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NewWindowRequestedEventHandler,
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::core::{BOOL, Interface, PWSTR, w};
use wry::{WebView, WebViewExtWindows};

use crate::{app::Action, privacy::Journal};

pub fn harden(view: &WebView) -> windows::core::Result<()> {
    let core = view.webview();
    // SAFETY: Wry owns these COM objects on the UI thread. Callbacks run on the
    // same apartment, own their captured values and never retain borrowed COM data.
    unsafe {
        let settings = core.Settings()?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        let autofill: ICoreWebView2Settings4 = settings.cast()?;
        autofill.SetIsPasswordAutosaveEnabled(false)?;
        autofill.SetIsGeneralAutofillEnabled(false)?;
        view.controller()
            .cast::<ICoreWebView2Controller4>()?
            .SetAllowExternalDrop(false)?;

        let mut token = 0;
        core.cast::<ICoreWebView2_18>()?
            .add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
    }
    Ok(())
}

pub fn restrict(
    view: &WebView,
    journal: Rc<Journal>,
    events: EventLoopProxy<Action>,
) -> windows::core::Result<()> {
    harden(view)?;
    let core = view.webview();
    let env = view.environment();
    // SAFETY: all callbacks run on the WebView's owning UI thread and capture
    // owned data. No IPC bridge is permitted on any remote page.
    unsafe {
        core.Settings()?.SetIsWebMessageEnabled(false)?;
        let mut token = 0;
        core.cast::<ICoreWebView2_22>()?
            .AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?;
        core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut uri = PWSTR::null();
                args.Request()?.Uri(&mut uri)?;
                if journal.blocked(&take_pwstr(uri)) {
                    let denied =
                        env.CreateWebResourceResponse(None, 403, w!("Forbidden"), w!(""))?;
                    args.SetResponse(&denied)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        // A denied, user-initiated popup with one exact destination is the only
        // signal accepted from the player. No generic commands or URL opening.
        let proxy = events.clone();
        core.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else {
                    return Ok(());
                };
                args.SetHandled(true)?;
                let mut user = BOOL::default();
                args.IsUserInitiated(&mut user)?;
                if !user.as_bool() {
                    return Ok(());
                }
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                if take_pwstr(uri) == "https://settings.invalid/deezer-discord-rpc" {
                    let mut source = PWSTR::null();
                    sender.Source(&mut source)?;
                    if crate::policy::player(&take_pwstr(source)) {
                        let _ = proxy.send_event(Action::Menu("settings".into()));
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut ok = BOOL::default();
                args.IsSuccess(&mut ok)?;
                if !ok.as_bool() {
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    args.WebErrorStatus(&mut status)?;
                    if status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                        let _ = events.send_event(Action::Offline);
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}
