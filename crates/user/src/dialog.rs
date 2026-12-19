// SPDX-License-Identifier: MIT
//! Native task dialogs. Screen readers read their text when they open.

use std::ptr::{null, null_mut};
use windows_sys::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TD_INFORMATION_ICON, TD_WARNING_ICON,
    TDCBF_CLOSE_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION, TDF_USE_COMMAND_LINKS, TaskDialogIndirect,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Shows a dialog with a Close button and one command for each choice, and returns the number of the
/// chosen one.
pub fn choose(
    title: &str,
    heading: &str,
    text: &str,
    choices: &[String],
    is_warning: bool,
) -> Result<Option<usize>, String> {
    const FIRST: i32 = 100;
    let (title, heading, text) = (wide(title), wide(heading), wide(text));
    let labels: Vec<Vec<u16>> = choices.iter().map(|c| wide(c)).collect();
    let buttons: Vec<TASKDIALOG_BUTTON> = labels
        .iter()
        .zip(FIRST..)
        .map(|(label, id)| TASKDIALOG_BUTTON {
            nButtonID: id,
            pszButtonText: label.as_ptr(),
        })
        .collect();
    let mut flags = TDF_ALLOW_DIALOG_CANCELLATION;
    if !buttons.is_empty() {
        flags |= TDF_USE_COMMAND_LINKS;
    }
    let icon = if is_warning {
        TD_WARNING_ICON
    } else {
        TD_INFORMATION_ICON
    };
    let config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: flags,
        dwCommonButtons: TDCBF_CLOSE_BUTTON,
        pszWindowTitle: title.as_ptr(),
        Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: icon },
        pszMainInstruction: heading.as_ptr(),
        pszContent: text.as_ptr(),
        cButtons: buttons.len() as u32,
        pButtons: if buttons.is_empty() {
            null()
        } else {
            buttons.as_ptr()
        },
        ..Default::default()
    };
    let mut pressed = 0;
    // SAFETY: all texts end with 0 and live until the dialog is closed.
    let result = unsafe { TaskDialogIndirect(&config, &mut pressed, null_mut(), null_mut()) };
    if result != 0 {
        return Err(format!("The dialog could not be shown: {result:#x}"));
    }
    Ok(usize::try_from(pressed - FIRST)
        .ok()
        .filter(|i| *i < choices.len()))
}
