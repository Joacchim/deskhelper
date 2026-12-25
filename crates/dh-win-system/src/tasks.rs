use std::path::Path;

use windows::core::BSTR;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::TaskScheduler::{
    ITaskFolder, ITaskService, TaskScheduler, TASK_CREATE_OR_UPDATE, TASK_LOGON_SERVICE_ACCOUNT,
};
use windows::Win32::System::Variant::VARIANT;

use crate::Error;

const FOLDER: &str = "deskhelper";
/// Checks for an update at start-up, at each sign-in and daily (D41).
pub const CHECK_TASK: &str = "update-check";
/// Installs a ready update, started on demand by deskhelper (D42).
pub const APPLY_TASK: &str = "update-apply";
/// SYSTEM and administrators control the apply task; every signed-in account may read and
/// start it, which only installs a package our key signed (D41).
const APPLY_SDDL: &str = "D:(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;AU)";

/// COM for this thread, released on drop.
struct Com;

impl Com {
    #[allow(unsafe_code)]
    fn init() -> Self {
        // SAFETY: initialising COM takes no pointer; a thread already initialised in another
        // mode keeps it, which the Task Scheduler accepts.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self
    }
}

impl Drop for Com {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: balances `CoInitializeEx` on this thread.
        unsafe { CoUninitialize() };
    }
}

#[allow(unsafe_code)]
fn service() -> Result<ITaskService, Error> {
    // SAFETY: creates the in-process Task Scheduler object; COM is initialised by the caller.
    let service: ITaskService =
        unsafe { CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER) }.map_err(Error::win("TaskScheduler"))?;
    let none = VARIANT::default();
    // SAFETY: connects to the local service as the current account.
    unsafe { service.Connect(&none, &none, &none, &none) }.map_err(Error::win("ITaskService::Connect"))?;
    Ok(service)
}

#[allow(unsafe_code)]
fn folder(service: &ITaskService, create: bool) -> Result<Option<ITaskFolder>, Error> {
    // SAFETY: the folder paths are owned BSTRs alive for each call.
    unsafe {
        if let Ok(f) = service.GetFolder(&BSTR::from(format!("\\{FOLDER}"))) {
            return Ok(Some(f));
        }
        if !create {
            return Ok(None);
        }
        let root = service.GetFolder(&BSTR::from("\\")).map_err(Error::win("GetFolder(\\)"))?;
        root.CreateFolder(&BSTR::from(FOLDER), &VARIANT::default()).map(Some).map_err(Error::win("CreateFolder"))
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The XML of one task running `exe` with `argument` as SYSTEM.
fn task_xml(exe: &Path, argument: &str, description: &str, triggers: &str, time_limit: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>{description}</Description></RegistrationInfo>
  <Triggers>{triggers}</Triggers>
  <Principals><Principal id="System"><UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>{time_limit}</ExecutionTimeLimit>
  </Settings>
  <Actions Context="System"><Exec><Command>{exe}</Command><Arguments>{argument}</Arguments></Exec></Actions>
</Task>"#,
        exe = escape(&exe.display().to_string()),
    )
}

/// Registers both tasks to run `exe` (`dh-update-task.exe`), replacing earlier ones (D41).
#[allow(unsafe_code)]
pub fn register_tasks(exe: &Path) -> Result<(), Error> {
    let _com = Com::init();
    let service = service()?;
    let Some(folder) = folder(&service, true)? else { return Ok(()) };
    // A missed daily run happens as soon as the PC is on again (`StartWhenAvailable`).
    let check_triggers = "<BootTrigger/><LogonTrigger/><CalendarTrigger><StartBoundary>2026-01-01T12:00:00</StartBoundary><ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay></CalendarTrigger>";
    let check = task_xml(exe, "check", "deskhelper: look for an update", check_triggers, "PT1H");
    let apply = task_xml(exe, "apply", "deskhelper: install the ready update", "", "PT30M");
    for (name, xml, sddl) in [(CHECK_TASK, check, None), (APPLY_TASK, apply, Some(APPLY_SDDL))] {
        let sddl = sddl.map_or_else(VARIANT::default, |s| VARIANT::from(BSTR::from(s)));
        // SAFETY: every argument is an owned BSTR or VARIANT alive for the call.
        unsafe {
            folder.RegisterTask(
                &BSTR::from(name),
                &BSTR::from(xml),
                TASK_CREATE_OR_UPDATE.0,
                &VARIANT::from(BSTR::from("SYSTEM")),
                &VARIANT::default(),
                TASK_LOGON_SERVICE_ACCOUNT,
                &sddl,
            )
        }
        .map_err(Error::win("RegisterTask"))?;
    }
    Ok(())
}

/// Removes both tasks and their folder; absent ones are no error.
#[allow(unsafe_code)]
pub fn unregister_tasks() -> Result<(), Error> {
    let _com = Com::init();
    let service = service()?;
    let Some(folder) = folder(&service, false)? else { return Ok(()) };
    for name in [CHECK_TASK, APPLY_TASK] {
        // SAFETY: the name is an owned BSTR alive for the call.
        let _ = unsafe { folder.DeleteTask(&BSTR::from(name), 0) };
    }
    // SAFETY: as above.
    let root = unsafe { service.GetFolder(&BSTR::from("\\")) }.map_err(Error::win("GetFolder(\\)"))?;
    // SAFETY: as above.
    let _ = unsafe { root.DeleteFolder(&BSTR::from(FOLDER), 0) };
    Ok(())
}

/// Starts the apply task, as any signed-in account may (D42).
#[allow(unsafe_code)]
pub fn start_apply_task() -> Result<(), Error> {
    let _com = Com::init();
    let service = service()?;
    let Some(folder) = folder(&service, false)? else {
        return Err(Error::Windows {
            what: "the deskhelper task folder is missing",
            source: windows::core::Error::empty(),
        });
    };
    // SAFETY: as above.
    let task = unsafe { folder.GetTask(&BSTR::from(APPLY_TASK)) }.map_err(Error::win("GetTask(update-apply)"))?;
    // SAFETY: runs the registered task with no parameters.
    unsafe { task.Run(&VARIANT::default()) }.map(|_| ()).map_err(Error::win("IRegisteredTask::Run"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_runs_its_program_as_system_with_the_path_escaped() {
        let xml =
            task_xml(Path::new("C:\\Program Files\\A&B\\dh-update-task.exe"), "check", "d", "<BootTrigger/>", "PT1H");
        assert!(xml.contains("<Command>C:\\Program Files\\A&amp;B\\dh-update-task.exe</Command>"), "{xml}");
        assert!(xml.contains("<Arguments>check</Arguments>"));
        assert!(xml.contains("<UserId>S-1-5-18</UserId>"));
        assert!(xml.contains("<Triggers><BootTrigger/></Triggers>"));
    }
}
