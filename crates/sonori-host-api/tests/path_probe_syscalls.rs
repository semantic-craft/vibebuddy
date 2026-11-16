use sonori_app::CliArgs;
use sonori_contract::{SpeakerIdentity, UserIntent};
use sonori_host_api::{
    apply_host_intent, project_workbench, HostIntentEnvelope, HostRuntimeCore,
    LineupLifecycleFilter,
};
use std::hint::black_box;
use std::mem::size_of;
use std::time::Duration;

#[repr(C)]
#[derive(Default)]
struct TaskEventsInfo {
    faults: i32,
    pageins: i32,
    cow_faults: i32,
    messages_sent: i32,
    messages_received: i32,
    syscalls_mach: i32,
    syscalls_unix: i32,
    csw: i32,
}

extern "C" {
    fn mach_task_self() -> u32;
    fn task_info(
        target_task: u32,
        flavor: u32,
        task_info_out: *mut TaskEventsInfo,
        count: *mut u32,
    ) -> i32;
}

fn read_unix_syscalls() -> i32 {
    let mut info = TaskEventsInfo::default();
    let mut count = (size_of::<TaskEventsInfo>() / size_of::<i32>()) as u32;
    unsafe {
        let _ = task_info(mach_task_self(), 2, &mut info, &mut count);
    }
    info.syscalls_unix
}

#[test]
fn project_workbench_executes_zero_unix_syscalls_when_not_isolated() {
    let mut core = HostRuntimeCore::from_cli_args(CliArgs {
        ui_smoke_test: true,
        ..CliArgs::default()
    })
    .expect("create HostRuntimeCore");

    for idx in 0..50 {
        let missing = SpeakerIdentity {
            source: "codex".to_string(),
            session_id: format!("project:/Users/nonexistent_sonori_zero_syscall_{idx}"),
        };
        apply_host_intent(
            &mut core,
            HostIntentEnvelope::Contract(UserIntent::SetSpeakerRate {
                speaker: missing,
                rate_milli: 1000,
            }),
        );
    }

    core.is_isolated = false;
    let _ = core.poll_and_advance();
    core.path_prober.wait_settled(Duration::from_millis(250));
    let _ = core.poll_and_advance();
    let warm = project_workbench(&core);
    assert_eq!(warm.lineup_wall.lifecycle_filter, LineupLifecycleFilter::Active);
    assert_eq!(warm.lineup_wall.inactive_speaker_count, 50);

    let sys_before = read_unix_syscalls();
    let snap = project_workbench(black_box(&core));
    let sys_after = read_unix_syscalls();

    assert_eq!(
        sys_after - sys_before,
        0,
        "project_workbench must execute 0 Unix syscalls on projection thread"
    );
    assert_eq!(snap.lineup_wall.inactive_speaker_count, 50);
    core.path_prober.shutdown();
    core.session.shutdown();
}
