//! What draws the windows (#89, #206): OpenGL (eframe's glow), or the system's own graphics API
//! through eframe's wgpu with that one backend only ([`GPU`]): Direct3D 12 on Windows, Vulkan on
//! Linux (Wayland and X11 windows alike), Metal on macOS. View → Draw with picks one, from the
//! next start. Windows draws with Direct3D by default (#89); Linux and macOS keep OpenGL by
//! default until Vulkan and Metal have clean reports from real graphics cards (#206), as
//! Direct3D had before it became Windows' default.
//!
//! The windows always open: when the chosen way can't start (no driver for it, a virtual
//! machine, Remote Desktop), the next is tried, and the reason is logged. A start with the
//! system's API that ends before its first frame (a crash or a kill inside the driver) is
//! remembered, and so is one whose first frame doesn't come within [`FIRST_FRAME_WITHIN`] (MDM
//! starts again, the next way): the next starts pass over it, and View → Draw with says why,
//! since when and when MDM tries it again. A graphics card lost while MDM runs (a driver update
//! or reset) starts MDM again; a second loss soon after counts as the API failing. OpenGL's too:
//! a paint that fails (eframe couldn't make the context current on a window, #1448) is skipped
//! and tried again, and a window whose paints keep failing is a lost device ([`gl_lost`]). A way
//! that can't start just after a loss isn't remembered ([`after_loss`]): the driver may still be
//! resetting (#1974: Direct3D 12 found only WARP, not the card, and passed the card over for a
//! month). The same code does all of this on every system: only [`GPU`] and the backend in
//! `gpu::options` differ.
//!
//! A failure isn't remembered for good (#1205: one slow start just after Windows started kept a
//! laptop on OpenGL from then on). Its file keeps when it happened, on which adapter and driver,
//! and this computer's graphics drivers then ([`drivers`]); the way is tried again after a driver
//! update or another card (the usual fix), after a while that depends on the reason ([`wait`]),
//! or when chosen again in View → Draw with. A try again that fails is remembered again, and
//! waits twice as long, so a way that fails every time (#847's cards) costs a bad start rarely. A
//! first frame late in the first minutes of a start with the session, or while the processors
//! were saturated by other programs, is the busy computer's more likely than the API's: it is
//! tried again at the next start ([`verdict`]). While they are saturated, the wait for the first
//! frame counts a sixth ([`FirstFrameWatch`], #2729): a healthy card on a busy computer drew
//! after more than 10 s, and Direct3D 12, OpenGL and WARP were passed over for a week.
//!
//! Windows 7's build has no wgpu (no Direct3D 12 there): OpenGL only, as on the BSDs; when it
//! can't start, MDM says so in a message box (main.rs) instead of ending without a word.
//!
//! Windows: a card without Direct3D 12 draws with OpenGL, and with Direct3D 12 on Microsoft's
//! software renderer (WARP) once OpenGL fails here (#847), remembered (`opengl-unfit.txt`, tried
//! again as above): it can't start, it is too old to draw MDM ([`gl_unfit`], #835), its
//! first frame doesn't come within [`FIRST_FRAME_WITHIN`], its last start ended before its first
//! frame, or the window froze or MDM crashed inside its driver ([`gl_driver_frame`],
//! [`gl_crash_frame`]: the crash report's window reads that from the freeze's or the crash's
//! stack; the cards of #847 froze or crashed there while showing a frame, #1659's crashed).
//! WARP draws right on those cards, but keeps the processor busier, so OpenGL comes
//! first. WARP failing too is remembered apart (`direct3d-software-failed.txt`), and OpenGL draws.
//! Direct3D 12 on a card is remembered the same way (`direct3d-failed.txt`) and OpenGL draws next:
//! the window froze inside its driver ([`d3d_driver_frame`]) or in wgpu's wait for the card
//! ([`d3d_wait_frame`]), or MDM crashed inside the card maker's driver ([`d3d_crash_frame`]).
//!
//! Windows without a graphics card's driver (#476: Windows Server, a virtual machine, Remote
//! Desktop): WARP draws, and costs many times the processor Mesa's software OpenGL (llvmpipe)
//! does for the same windows. MDM offers to download llvmpipe then (never by itself:
//! `mdm_tools::mesa`, the offer in `softgl.rs`); once it is in the data folder, it draws before WARP
//! ([`Attempt::Llvmpipe`]: Mesa's `opengl32.dll` loaded in place of Windows' own, win32.rs
//! `load_mesa`), wherever Windows' own OpenGL hasn't started first in that start (it can't be
//! replaced once loaded). Its starts are watched like the others, and its failure is remembered
//! (`llvmpipe-failed.txt`, tried again when another Mesa is installed or as [`wait`] says): a
//! llvmpipe that can't draw here leaves WARP to draw.
//! Linux and macOS remember no OpenGL failure ([`WATCH_GL`]): their OpenGL is their default, and
//! their way out is Vulkan or Metal, chosen in View → Draw with.
//!
//! Testing overrides, in this order: `/renderer <name>` on the command line, then
//! `MDM_RENDERER=<name>`. Names: `opengl` (`gl`); `llvmpipe` (`mesa`, Windows, once it is
//! downloaded: then WARP, then OpenGL); `direct3d` (`d3d`) on Windows, `vulkan` (`vk`)
//! on Linux, `metal` on macOS, or `gpu` for whichever this system has; `warp` (Windows),
//! `vulkan-software` (`lavapipe`, Linux) or `software`: the system's API drawn by a software
//! renderer (Microsoft's WARP, Mesa's lavapipe), as on a computer without a graphics driver.
//! Another system's name is ignored. Off-screen test copies also take `MDM_TEST_GL_VERSION=2.1`:
//! the version OpenGL says it is, as an old card's driver does; `MDM_TEST_NO_HARDWARE=1` (no
//! card's driver; debug builds only, `after-loss`: none in a start just after a lost card, as
//! while its driver resets: [`reset_testing`]), `MDM_TEST_NO_SOFTWARE=1` (no software renderer
//! either),
//! `MDM_TEST_NO_FIRST_FRAME=opengl` (only OpenGL's first frame never comes; `llvmpipe`: only
//! Mesa's llvmpipe's; `direct3d`, `vulkan`, `metal`: only that API's, on any adapter) and
//! `MDM_TEST_GL_STALL=1` (the window stalls once while OpenGL draws, as in a driver's present);
//! debug builds only, `MDM_TEST_GL_CRASH=1` (MDM crashes once while OpenGL draws, as inside its
//! driver: [`gl_crash_testing`]).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

/// A choice of View → Draw with, as saved in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Api {
    #[serde(rename = "opengl")]
    OpenGl,
    #[serde(rename = "direct3d")]
    Direct3D,
    #[serde(rename = "vulkan")]
    Vulkan,
    #[serde(rename = "metal")]
    Metal,
}

impl Api {
    /// Its name in the log and the crash reports (the menu's are translated texts, app.rs).
    pub fn name(self) -> &'static str {
        match self {
            Api::OpenGl => "OpenGL",
            Api::Direct3D => "Direct3D 12",
            Api::Vulkan => "Vulkan",
            Api::Metal => "Metal",
        }
    }

    /// The first part of its files' names in the data folder (`direct3d-failed.txt`…).
    fn key(self) -> &'static str {
        match self {
            Api::OpenGl => "opengl",
            Api::Direct3D => "direct3d",
            Api::Vulkan => "vulkan",
            Api::Metal => "metal",
        }
    }
}

/// The system's own graphics API, through wgpu (build.rs sets `gpu` where wgpu is built):
/// Direct3D 12 on Windows, Vulkan on Linux, Metal on macOS. None elsewhere (the BSDs: OpenGL
/// only).
pub const GPU: Option<Api> = if !cfg!(gpu) {
    None
} else if cfg!(windows) {
    Some(Api::Direct3D)
} else if cfg!(target_os = "macos") {
    Some(Api::Metal)
} else {
    Some(Api::Vulkan)
};

/// What draws when the user chose nothing (the settings' `renderer: None`): Direct3D on Windows
/// (#89), OpenGL elsewhere (#206: Vulkan and Metal are choices until real cards have tried them).
/// 32-bit Windows draws with OpenGL too: there wgpu's Direct3D 12 can't make egui's pipeline
/// ("The parameter is incorrect", tried on an NVIDIA card), and the windows MDM opened after
/// falling back stayed blank. So does Windows 7's build, which has no wgpu (no `gpu`: Windows 7
/// has no Direct3D 12, docs/windows-7.md).
pub const DEFAULT: Api = if cfg!(all(windows, not(target_arch = "x86"), gpu)) {
    Api::Direct3D
} else {
    Api::OpenGl
};

/// What the setting means here: OpenGL, or this system's API; [`DEFAULT`] when nothing was
/// chosen, or another system's API was (a settings file brought from another computer).
pub fn chosen(setting: Option<Api>) -> Api {
    setting
        .filter(|&a| a == Api::OpenGl || Some(a) == GPU)
        .unwrap_or(DEFAULT)
}

/// OpenGL's starts are watched and its failures remembered, so the next starts draw with the
/// system's API on its software renderer instead: Windows only (#847: WARP, part of every
/// Windows 10 and 11, draws MDM right on the cards whose OpenGL froze, crashed or drew garbage).
/// Linux and macOS keep their plans: OpenGL is their default (#206), Mesa's software Vulkan is
/// no better a way out than its OpenGL, and macOS has no software Metal.
pub const WATCH_GL: bool = cfg!(windows);

/// How long a watched start with the system's API may take to its first frame before MDM starts
/// again the next way (a driver stuck in its first present, a window that never shows). Generous:
/// a slow computer just after it starts (#57) can take seconds. Time with the processors
/// saturated counts a sixth ([`FirstFrameWatch`]): up to a minute then.
#[cfg(gpu)]
const FIRST_FRAME_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// Which graphics adapters a start with the system's API may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adapters {
    /// A graphics card's driver only.
    Hardware,
    /// A software renderer only (Microsoft's WARP, Mesa's lavapipe).
    Software,
    /// A card first, else a software renderer: the last way to open the windows at all.
    Any,
    /// None at all: the API fails to start (`MDM_RENDERER=gpu-none`, or `direct3d-none`…, in
    /// off-screen test copies, to check the way back to OpenGL).
    Nothing,
}

/// One way to start drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attempt {
    OpenGl,
    /// The system's API ([`GPU`]).
    Gpu(Adapters),
    /// OpenGL through Mesa's software renderer, llvmpipe, downloaded into the data folder (#476,
    /// Windows): loaded before OpenGL starts, in place of Windows' own.
    Llvmpipe,
}

/// [`Attempt::Llvmpipe`]'s name in the log and the crash reports, which the crash report's window
/// reads back ([`drew_with_llvmpipe`]).
pub const LLVMPIPE_NAME: &str = "OpenGL (Mesa's llvmpipe)";

/// Was a session drawn with Mesa's llvmpipe, by what its crash report says drew it (`renderer`:
/// its first words, as [`started`] gives them to the crash reports)?
pub fn drew_with_llvmpipe(renderer: &str) -> bool {
    renderer.starts_with(LLVMPIPE_NAME)
}

/// Where Mesa's llvmpipe can draw: Windows (Linux and macOS have their own software OpenGL, and
/// their OpenGL is their default).
pub const LLVMPIPE_HERE: bool = cfg!(windows);

impl Attempt {
    pub fn api(self) -> Api {
        match self {
            Attempt::OpenGl | Attempt::Llvmpipe => Api::OpenGl,
            Attempt::Gpu(_) => GPU.unwrap_or(Api::OpenGl),
        }
    }

    fn name(self) -> &'static str {
        match (self, GPU) {
            (Attempt::Llvmpipe, _) => LLVMPIPE_NAME,
            (Attempt::OpenGl, _) | (_, None) => "OpenGL",
            (Attempt::Gpu(Adapters::Software), Some(Api::Direct3D)) => "Direct3D 12 (WARP)",
            (Attempt::Gpu(Adapters::Software), Some(Api::Vulkan)) => "Vulkan (software)",
            (Attempt::Gpu(Adapters::Software), Some(Api::Metal)) => "Metal (software)",
            (Attempt::Gpu(_), Some(api)) => api.name(),
        }
    }
}

/// A testing override's name. Another system's API isn't built here: no attempt.
fn parse(name: &str) -> Option<Attempt> {
    let name = name.trim().to_ascii_lowercase();
    // `<name>-none` (off-screen test copies): that API, with no adapter at all.
    if let Some(base) = name.strip_suffix("-none") {
        return match parse(base) {
            Some(Attempt::Gpu(_)) if crate::offscreen() => Some(Attempt::Gpu(Adapters::Nothing)),
            _ => None,
        };
    }
    let (api, adapters) = match name.as_str() {
        "opengl" | "gl" | "glow" => return Some(Attempt::OpenGl),
        "llvmpipe" | "mesa" => return LLVMPIPE_HERE.then_some(Attempt::Llvmpipe),
        "direct3d" | "d3d" | "d3d12" | "dx12" => (Some(Api::Direct3D), Adapters::Hardware),
        "warp" => (Some(Api::Direct3D), Adapters::Software),
        "vulkan" | "vk" => (Some(Api::Vulkan), Adapters::Hardware),
        "vulkan-software" | "lavapipe" => (Some(Api::Vulkan), Adapters::Software),
        "metal" => (Some(Api::Metal), Adapters::Hardware),
        "gpu" | "wgpu" => (GPU, Adapters::Hardware),
        "software" => (GPU, Adapters::Software),
        _ => return None,
    };
    (api.is_some() && api == GPU).then_some(Attempt::Gpu(adapters))
}

/// What the data folder remembers about this computer, read as MDM starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// The system's API failed here on the graphics card (`direct3d-failed.txt`).
    pub card_failed: bool,
    /// ... and on its software renderer (`direct3d-software-failed.txt`: WARP).
    pub software_failed: bool,
    /// OpenGL can't draw MDM here (`opengl-unfit.txt`): it failed to start, is too old
    /// ([`gl_unfit`]), drew no first frame, or froze inside its driver (Windows, #835, #847).
    pub gl_failed: bool,
    /// Mesa's llvmpipe is in the data folder (#476, Windows: `tools/mesa/`).
    pub llvmpipe: bool,
    /// ... and failed here (`llvmpipe-failed.txt`).
    pub llvmpipe_failed: bool,
}

impl Known {
    /// Read as the app starts: a start that left its marker behind ended before its first frame,
    /// and is remembered as that; a failure whose time to be passed over is up, or from before a
    /// driver update, isn't counted: that way is tried again ([`verdict`], #1205).
    pub fn read() -> Known {
        let llvmpipe = mesa_dll().is_some();
        let card_failed = failed_before(Way::Card);
        let gl_failed = failed_before(Way::OpenGl);
        Known {
            // Before the software renderer's failure is read: the menu says the card's first.
            card_failed: card_failed && !(gl_failed && card_tried_early()),
            software_failed: failed_before(Way::Software),
            gl_failed,
            llvmpipe,
            llvmpipe_failed: llvmpipe && failed_before(Way::Llvmpipe),
        }
    }

    /// Only looked at (the crash report's window: its report may be about a start not yet
    /// drawn, which counts as failed).
    pub fn suspect() -> Known {
        let any = |w: Way| {
            w.files()
                .is_some_and(|(starting, failed)| starting.exists() || failed.exists())
        };
        Known {
            card_failed: any(Way::Card),
            software_failed: any(Way::Software),
            gl_failed: any(Way::OpenGl),
            llvmpipe: mesa_dll().is_some(),
            llvmpipe_failed: any(Way::Llvmpipe),
        }
    }
}

/// The ways to try, in order, and which of them are watched (see [`run`]).
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub attempts: Vec<Attempt>,
    /// The starts watched: each one's start is marked until its first frame, which must come in
    /// time, and its failure is remembered, so the next start goes on to the next way. The app's
    /// own plan's only (not an override's, nor the crash report's window's).
    pub watch: Vec<Attempt>,
    /// Why the first way is the one tried first, for the log and the crash reports.
    pub because: Because,
    /// An OpenGL that can't draw MDM ([`gl_unfit`]) ends this start, is remembered, and MDM
    /// starts again without it: the app's own starts (not an override's, nor the crash report's,
    /// which only passes over one already remembered).
    pub gl_checked: bool,
}

#[cfg(test)]
impl Plan {
    /// Is any of its starts watched?
    pub fn watched(&self) -> bool {
        !self.watch.is_empty()
    }
}

/// Why a plan's first way is tried first (#280: a report drawn with OpenGL where Direct3D is the
/// default must say why).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Because {
    /// Chosen in View → Draw with.
    Chosen,
    /// Nothing chosen (or another system's API): this system's default.
    Default,
    /// `/renderer` or `MDM_RENDERER`.
    Override,
    /// The system's API is the choice, but it failed here before on the card: OpenGL until it is
    /// chosen again.
    FailedBefore,
    /// OpenGL can't draw MDM here (remembered): the system's API, on a software renderer if it
    /// failed on the card, until OpenGL is chosen again.
    OpenGlUnfit,
    /// View → Draw with → Software (#2729).
    Software,
    /// `--software-drawing` (#2729).
    SoftwareSwitch,
    /// Software drawing asked, but every software renderer here failed before: the setting's
    /// way instead.
    SoftwareFailed,
}

impl Because {
    /// Its words after "Drawing with: …" (`api`: the system's API's name): a failure's say when,
    /// and when it is tried again (#1205).
    fn words(self, api: &str) -> String {
        let said = |w: Way| {
            w.record()
                .lock()
                .ok()
                .and_then(|r| r.as_ref().map(|f| f.said(unix_now())))
                .unwrap_or_default()
        };
        match self {
            Because::Chosen => "chosen in View → Draw with".into(),
            Because::Default => "the default here".into(),
            Because::Override => "the testing override (/renderer, MDM_RENDERER)".into(),
            Because::OpenGlUnfit => format!("OpenGL can't draw MDM here: {}", said(Way::OpenGl)),
            Because::FailedBefore => format!("{api} failed here before: {}", said(Way::Card)),
            Because::Software => "software drawing, chosen in View → Draw with".into(),
            Because::SoftwareSwitch => "software drawing, --software-drawing".into(),
            Because::SoftwareFailed => {
                let which = if LLVMPIPE_HERE && mesa_dll().is_some() {
                    Way::Llvmpipe
                } else {
                    Way::Software
                };
                format!("software drawing failed here before: {}", said(which))
            }
        }
    }
}

/// View → Draw with → Software (#2729): a software renderer draws, whatever the graphics card's
/// driver does. For a driver that draws MDM wrongly without failing (stretched triangles, icons
/// as squares, text as black blocks): MDM can't see that, so it never falls back by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Software {
    /// Not asked: the setting's way (or [`DEFAULT`]).
    Off,
    /// Chosen in View → Draw with (the settings' `software_drawing`).
    Chosen,
    /// `--software-drawing` on the command line: this start only, for a window that can't be
    /// seen at all to be chosen from.
    Switch,
}

/// Where a software renderer can draw MDM when asked ([`Software`]): Windows (Mesa's llvmpipe
/// once downloaded, else Direct3D 12 on WARP, part of every Windows 10 and 11) and Linux (Vulkan
/// on Mesa's lavapipe, llvmpipe's Vulkan driver). macOS has no software Metal in wgpu, and eframe
/// can't ask Apple's OpenGL for its software renderer: the choice isn't offered there. Windows
/// 7's build (no wgpu, so no Draw with menu) has Mesa's llvmpipe only, once downloaded: the
/// switch only.
pub const SOFTWARE_HERE: bool = cfg!(any(windows, all(gpu, target_os = "linux")));

/// Direct3D 12 on WARP can draw MDM: not on 32-bit Windows, where wgpu's Direct3D 12 can't make
/// egui's pipeline (see [`DEFAULT`]), WARP's included; Mesa's llvmpipe is the software way there.
const WARP_DRAWS: bool = !cfg!(all(windows, target_arch = "x86"));

/// `--software-drawing` (or `/software-drawing`) among the arguments: [`Software::Switch`].
pub fn software_switch(args: &[String]) -> bool {
    args.iter().any(|a| {
        a.trim_start_matches(['/', '-'])
            .eq_ignore_ascii_case("software-drawing")
    })
}

/// What this start asks of software drawing: the switch, else the setting.
pub fn software_asked(setting: bool, args: &[String]) -> Software {
    if software_switch(args) {
        Software::Switch
    } else if setting {
        Software::Chosen
    } else {
        Software::Off
    }
}

/// This start's plan asked for a software renderer ([`plan_for`], set by [`run`]), for View →
/// Draw with's note when none drew.
static ASKED_SOFTWARE: AtomicBool = AtomicBool::new(false);

/// Did this start's plan ask for a software renderer?
#[cfg_attr(not(gpu), allow(dead_code))]
pub fn asked_software() -> bool {
    ASKED_SOFTWARE.load(Ordering::Relaxed)
}

/// Can a software renderer draw MDM here, now (View → Draw with → Software enabled)? 32-bit
/// Windows: only once Mesa's llvmpipe is downloaded.
#[cfg_attr(not(gpu), allow(dead_code))]
pub fn software_possible() -> bool {
    SOFTWARE_HERE && ((GPU.is_some() && WARP_DRAWS) || mesa_dll().is_some())
}

/// The software ways to try, in order, before OpenGL (Mesa's llvmpipe where downloaded, the
/// system's API on its software renderer), each left out once it failed here: none where no
/// software renderer is left to draw.
fn software_ways(known: Known) -> Vec<Attempt> {
    let mut ways = Vec::new();
    if !SOFTWARE_HERE {
        return ways;
    }
    if LLVMPIPE_HERE && known.llvmpipe && !known.llvmpipe_failed {
        ways.push(Attempt::Llvmpipe);
    }
    if GPU.is_some() && WARP_DRAWS && !known.software_failed {
        ways.push(Attempt::Gpu(Adapters::Software));
    }
    ways
}

/// [`plan`], with View → Draw with → Software or `--software-drawing` ([`Software`], #2729): the
/// software renderers first, each start watched (one that fails, or ends before its first frame,
/// is remembered and passed over at the next start), then OpenGL and the system's API on any
/// adapter, so the windows always open. A software renderer that failed here is left out; with
/// none left, the setting's own plan, which says why. It can't loop: each watched way that fails
/// drops out of the next plan, and the plan with none left is the setting's, as without the
/// choice. The testing override still comes first.
pub fn plan_for(
    setting: Option<Api>,
    software: Software,
    overridden: Option<&str>,
    known: Known,
) -> Plan {
    let mut fallback = plan(setting, overridden, known);
    if software == Software::Off || fallback.because == Because::Override {
        return fallback;
    }
    let ways = software_ways(known);
    if ways.is_empty() {
        // Each one here failed before: said why. Else there is none (macOS, the BSDs, Windows 7
        // or 32-bit Windows without Mesa's llvmpipe downloaded).
        let all = software_ways(Known {
            software_failed: false,
            llvmpipe_failed: false,
            ..known
        });
        if all.is_empty() {
            tracing::warn!("software drawing asked, but no software renderer draws MDM here");
        } else {
            fallback.because = Because::SoftwareFailed;
        }
        return fallback;
    }
    let mut attempts = ways.clone();
    attempts.push(Attempt::OpenGl);
    if GPU.is_some() {
        attempts.push(Attempt::Gpu(Adapters::Any));
    }
    Plan {
        watch: ways,
        attempts,
        because: match software {
            Software::Switch => Because::SoftwareSwitch,
            _ => Because::Software,
        },
        gl_checked: true,
    }
}

/// What to try: the override if any (then the other way), else the setting (or [`DEFAULT`]).
/// Only OpenGL where wgpu isn't built.
///
/// The system's API chosen: on the card, unless it failed there before; then OpenGL, and the
/// system's API on a software renderer last (Remote Desktop, a virtual machine: no card's
/// driver, and Windows' own OpenGL 1.1 can't draw MDM). OpenGL chosen: OpenGL, the system's API
/// (card, else software) only if OpenGL can't start.
///
/// `known.gl_failed`: this computer's OpenGL can't draw MDM (remembered, Windows: #835, #847). It
/// becomes the last way, after the system's API on the card (unless that failed here before) and
/// on its software renderer (unless that failed too: then OpenGL first, nothing else drew),
/// whatever the setting; an override still gets it. A card without Direct3D 12 on Windows:
/// `[OpenGL, any]`, then `[WARP, OpenGL]` once OpenGL failed there.
///
/// `known.llvmpipe` (Mesa's llvmpipe downloaded here, Windows, #476): it comes just before the
/// system's API on its software renderer (WARP), unless OpenGL comes before that (Windows' own
/// OpenGL, once started, can't be replaced in that start) or llvmpipe failed here. On a computer
/// without a graphics card's driver, once OpenGL is known not to draw MDM: `[llvmpipe, WARP,
/// OpenGL]`.
pub fn plan(setting: Option<Api>, overridden: Option<&str>, known: Known) -> Plan {
    let forced = overridden.and_then(|o| {
        let a = parse(o);
        if a.is_none() {
            tracing::warn!(
                "unknown renderer {o:?} (here: opengl{}): not used",
                GPU.map(|g| format!(", {}, software", g.key()))
                    .unwrap_or_default()
            );
        }
        a
    });
    let Known {
        card_failed,
        software_failed,
        gl_failed,
        ..
    } = known;
    let (card, soft, gl, any) = (
        Attempt::Gpu(Adapters::Hardware),
        Attempt::Gpu(Adapters::Software),
        Attempt::OpenGl,
        Attempt::Gpu(Adapters::Any),
    );
    let wants_gpu = Some(chosen(setting)) == GPU;
    // OpenGL passed over: it can't draw MDM here, and the software renderer is left to try.
    let skip_gl = gl_failed && GPU.is_some() && !software_failed;
    // Only this system's own choices count as chosen (chosen()).
    let as_set = if setting.is_some_and(|s| s == chosen(setting)) {
        Because::Chosen
    } else {
        Because::Default
    };
    let (mut attempts, because) = match forced {
        // OpenGL last, even one that can't draw MDM: the windows always open.
        Some(a @ Attempt::Gpu(_)) => (vec![a, gl], Because::Override),
        // llvmpipe, then what draws where it can't: WARP, OpenGL.
        Some(Attempt::Llvmpipe) => (vec![Attempt::Llvmpipe, soft, gl], Because::Override),
        Some(_) => (vec![gl, any], Because::Override),
        None if wants_gpu => {
            let mut ways = Vec::new();
            if !card_failed {
                ways.push(card);
            }
            if skip_gl {
                // OpenGL can't draw MDM here: the software renderer (what drew #835's card
                // right), OpenGL only if that can't start.
                ways.extend([soft, gl]);
            } else if card_failed {
                // Nothing left before OpenGL: then whatever adapter there is.
                ways.extend([gl, any]);
            } else {
                ways.extend([gl, soft]);
            }
            let because = match (card_failed, skip_gl) {
                (false, _) => as_set,
                (true, true) => Because::OpenGlUnfit,
                (true, false) => Because::FailedBefore,
            };
            (ways, because)
        }
        // OpenGL would have drawn first, but can't draw MDM: the system's API instead, on a
        // software renderer when it failed on the card here, else on the card if any.
        None if skip_gl => (
            vec![if card_failed { soft } else { any }, gl],
            Because::OpenGlUnfit,
        ),
        None => (vec![gl, any], as_set),
    };
    // Mesa's llvmpipe before WARP, where no OpenGL starts before it (see above).
    if forced.is_none()
        && LLVMPIPE_HERE
        && known.llvmpipe
        && !known.llvmpipe_failed
        && let Some(i) = attempts.iter().position(|&a| a == soft)
        && !attempts[..i].contains(&gl)
    {
        attempts.insert(i, Attempt::Llvmpipe);
    }
    let mut attempts: Vec<Attempt> = attempts
        .into_iter()
        .filter(|a| {
            GPU.is_some() || *a == Attempt::OpenGl || (LLVMPIPE_HERE && *a == Attempt::Llvmpipe)
        })
        .collect();
    let mut because = because;
    if forced.is_none() && GL_ONLY_WITH_LLVMPIPE {
        attempts = with_llvmpipe_gl_only(attempts, known);
        // llvmpipe first: OpenGL can't draw MDM here (the log and the crash reports say so).
        if attempts.first() == Some(&Attempt::Llvmpipe) {
            because = Because::OpenGlUnfit;
        }
    }
    let watch = match forced {
        Some(_) => Vec::new(),
        None => attempts
            .iter()
            .copied()
            .filter(|&a| watchable(&attempts, a, known, GL_ONLY_WITH_LLVMPIPE))
            .collect(),
    };
    Plan {
        watch,
        attempts,
        because,
        gl_checked: forced.is_none(),
    }
}

/// Windows 7's build (#2651): OpenGL is its only API (no Direct3D 12 there), so Mesa's llvmpipe
/// is its only way out when OpenGL can't draw MDM ([`with_llvmpipe_gl_only`]).
const GL_ONLY_WITH_LLVMPIPE: bool = GPU.is_none() && LLVMPIPE_HERE;

/// Where OpenGL is the only API (Windows 7's build, #2651), with Mesa's llvmpipe downloaded and
/// not failed here: llvmpipe first, once OpenGL is known not to draw MDM here (Windows' own
/// OpenGL 1.1, no graphics card's driver: `[llvmpipe, OpenGL]`); else after OpenGL
/// (`[OpenGL, llvmpipe]`: a graphics driver installed since, or OpenGL's failure forgotten),
/// where OpenGL failing starts MDM again with llvmpipe first ([`run`]: Windows' own OpenGL,
/// once loaded, can't be replaced in that start).
fn with_llvmpipe_gl_only(attempts: Vec<Attempt>, known: Known) -> Vec<Attempt> {
    let mut ways: Vec<Attempt> = attempts
        .into_iter()
        .filter(|&a| a != Attempt::Llvmpipe)
        .collect();
    if !known.llvmpipe || known.llvmpipe_failed {
        return ways;
    }
    if known.gl_failed {
        ways.insert(0, Attempt::Llvmpipe);
    } else {
        ways.push(Attempt::Llvmpipe);
    }
    ways
}

/// Is this way's start watched (in the app's own plan)? Only where remembering its failure
/// changes the next start's plan (else a way that never draws would start MDM again and again):
///
/// - the system's API on the card or on its software renderer, before OpenGL;
/// - OpenGL (Windows, [`WATCH_GL`]), not known to fail here, with the system's API on a software
///   renderer, or any adapter, after it (#847).
///
/// Never "any adapter" nor a way after OpenGL: OpenGL would come first again.
///
/// `gl_only` (Windows 7's build, [`GL_ONLY_WITH_LLVMPIPE`]): OpenGL not known to fail is watched
/// too, its failure being what brings Mesa's llvmpipe (offered, or first at the next start), and
/// llvmpipe with OpenGL after it (its failure leaves OpenGL).
fn watchable(attempts: &[Attempt], a: Attempt, known: Known, gl_only: bool) -> bool {
    let at = |w: Attempt| attempts.iter().position(|&x| x == w);
    // Mesa's llvmpipe, with WARP after it: its failure leaves WARP to draw.
    if a == Attempt::Llvmpipe {
        return at(a).is_some_and(|i| {
            attempts[i..].contains(&Attempt::Gpu(Adapters::Software))
                || (gl_only && attempts[i..].contains(&Attempt::OpenGl))
        });
    }
    if gl_only && a == Attempt::OpenGl {
        return !known.gl_failed && at(a).is_some();
    }
    let Some((i, gl)) = at(a).zip(at(Attempt::OpenGl)) else {
        return false;
    };
    match a {
        Attempt::Gpu(Adapters::Hardware | Adapters::Software) => i < gl,
        Attempt::OpenGl => {
            WATCH_GL
                && !known.gl_failed
                && attempts[gl..]
                    .iter()
                    .any(|w| matches!(w, Attempt::Gpu(Adapters::Software | Adapters::Any)))
        }
        _ => false,
    }
}

/// The testing override: `/renderer <name>` (or `--renderer`) among the arguments, else
/// `MDM_RENDERER`.
pub fn overridden(args: &[String]) -> Option<String> {
    args.iter()
        .position(|a| {
            a.trim_start_matches(['/', '-'])
                .eq_ignore_ascii_case("renderer")
        })
        .and_then(|i| args.get(i + 1).cloned())
        .or_else(|| std::env::var("MDM_RENDERER").ok())
        .filter(|s| !s.trim().is_empty())
}

/// `--self-check` (selfcheck.rs, #2544): can the system's API draw here? Asked as a start asks
/// it, with the same instance, adapter choice (a card first, else its software renderer: WARP)
/// and device, but without a window, and without the data folder's memory of failures (nothing
/// of it is read or written). The adapter's description, or why there is none. Windows only: on
/// Linux and macOS OpenGL draws by default, and Vulkan or Metal missing there stops nothing.
#[cfg(all(gpu, windows))]
pub fn probe() -> Result<String, String> {
    gpu::probe()
}

// ---- Remembering a way that failed ----------------------------------------------------------

/// Written before a watched start with the system's API on the card, removed once its first
/// frame is drawn.
const STARTING: &str = "starting";
/// Why the system's API couldn't draw here on the card; while it is there, the card isn't tried.
const FAILED: &str = "failed.txt";
/// The same two for its software renderer (WARP: `direct3d-software-failed.txt`).
const SOFTWARE_STARTING: &str = "software-starting";
const SOFTWARE_FAILED: &str = "software-failed.txt";
/// The same two for OpenGL (Windows): why it can't draw MDM here; while it is there, OpenGL is
/// the last way (#835, #847).
const GL_STARTING: &str = "opengl-starting";
const GL_FAILED: &str = "opengl-unfit.txt";
/// The same two for Mesa's llvmpipe (#476): why it can't draw here.
const LLVMPIPE_STARTING: &str = "llvmpipe-starting";
const LLVMPIPE_FAILED: &str = "llvmpipe-failed.txt";

/// A way whose failure is remembered in the data folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// The system's API on the graphics card.
    Card,
    /// The system's API on its software renderer (WARP, lavapipe).
    Software,
    /// OpenGL.
    OpenGl,
    /// OpenGL through Mesa's llvmpipe (#476).
    Llvmpipe,
}

impl Way {
    /// The way a start is, when its start is one that can be watched.
    fn of(a: Attempt) -> Option<Way> {
        match a {
            Attempt::Gpu(Adapters::Hardware) => Some(Way::Card),
            Attempt::Gpu(Adapters::Software) => Some(Way::Software),
            Attempt::OpenGl => Some(Way::OpenGl),
            Attempt::Llvmpipe => Some(Way::Llvmpipe),
            Attempt::Gpu(Adapters::Any | Adapters::Nothing) => None,
        }
    }

    /// Its files in the data folder: (starting, failed). None where there is no data folder, or
    /// no system's API for the card's and the software renderer's.
    fn files(self) -> Option<(PathBuf, PathBuf)> {
        match self {
            Way::Card => file(STARTING).zip(file(FAILED)),
            Way::Software => file(SOFTWARE_STARTING).zip(file(SOFTWARE_FAILED)),
            Way::OpenGl => mdm_ipc::data_dir().map(|d| (d.join(GL_STARTING), d.join(GL_FAILED))),
            Way::Llvmpipe => {
                mdm_ipc::data_dir().map(|d| (d.join(LLVMPIPE_STARTING), d.join(LLVMPIPE_FAILED)))
            }
        }
    }

    /// As the log names it.
    fn name(self) -> &'static str {
        match self {
            Way::Card => Attempt::Gpu(Adapters::Hardware).name(),
            Way::Software => Attempt::Gpu(Adapters::Software).name(),
            Way::OpenGl => "OpenGL",
            Way::Llvmpipe => LLVMPIPE_NAME,
        }
    }

    /// Its failure, as known in this process (remembered, or found in this start).
    fn record(self) -> &'static Mutex<Option<Failure>> {
        match self {
            Way::Card => &CARD_RECORD,
            Way::Software => &SOFTWARE_RECORD,
            Way::OpenGl => &GL_RECORD,
            Way::Llvmpipe => &LLVMPIPE_RECORD,
        }
    }

    fn index(self) -> usize {
        match self {
            Way::Card => 0,
            Way::Software => 1,
            Way::OpenGl => 2,
            Way::Llvmpipe => 3,
        }
    }
}

/// Why a way couldn't draw here, for View → Draw with's notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No adapter for it (no driver; only a software renderer when a card was wanted), or no
    /// way to draw to the window with it.
    NoAdapter,
    /// Its first frame didn't come within [`FIRST_FRAME_WITHIN`].
    NoFirstFrame,
    /// A start with it ended before its first frame (a crash or a kill in the driver).
    EndedEarly,
    /// The graphics card was lost twice within 10 minutes.
    LostTwice,
    /// OpenGL older than MDM can draw with ([`gl_unfit`], #835).
    TooOld,
    /// The window froze inside the driver ([`gl_driver_frame`], [`d3d_driver_frame`], #847) or
    /// waiting for the card ([`d3d_wait_frame`], #3345).
    FrozeInDriver,
    /// MDM crashed inside the driver ([`gl_crash_frame`], #1659; [`d3d_crash_frame`], #3292).
    CrashedInDriver,
    /// Anything else (the log has eframe's error).
    Other,
}

impl Why {
    const ALL: [Why; 8] = [
        Why::NoAdapter,
        Why::NoFirstFrame,
        Why::EndedEarly,
        Why::LostTwice,
        Why::TooOld,
        Why::FrozeInDriver,
        Why::CrashedInDriver,
        Why::Other,
    ];

    /// Its first line in the failure file.
    fn key(self) -> &'static str {
        match self {
            Why::NoAdapter => "no-adapter",
            Why::NoFirstFrame => "no-first-frame",
            Why::EndedEarly => "ended-early",
            Why::LostTwice => "lost-twice",
            Why::TooOld => "too-old",
            Why::FrozeInDriver => "froze-in-driver",
            Why::CrashedInDriver => "crashed-in-driver",
            Why::Other => "other",
        }
    }

    /// A failure file's text: its reason's key, then the details on the next line. An older one
    /// (one line of details) is `older`: `Other` from test builds before 0.5.0 (Direct3D's),
    /// `TooOld` from #835's (OpenGL's, which only knew that one).
    fn read(text: &str, older: Why) -> (Why, &str) {
        let (first, rest) = text.trim().split_once('\n').unwrap_or((text.trim(), ""));
        match Why::ALL.into_iter().find(|w| w.key() == first.trim()) {
            Some(w) => (w, rest.trim()),
            None => (older, text.trim()),
        }
    }
}

/// The system's API failed here (before this start, or in it) and wasn't chosen again since:
/// why (the first failure: the card's, when it was tried).
static GPU_FAILED: Mutex<Option<Why>> = Mutex::new(None);
/// OpenGL can't draw MDM here (remembered, or found in this start) and wasn't chosen again since:
/// why.
static GL_FAILED_WHY: Mutex<Option<Why>> = Mutex::new(None);
/// Mesa's llvmpipe can't draw here (remembered, or found in this start): why.
static LLVMPIPE_FAILED_WHY: Mutex<Option<Why>> = Mutex::new(None);

/// Each way's failure, as its file has it (for the log, the crash reports and View → Draw with).
static CARD_RECORD: Mutex<Option<Failure>> = Mutex::new(None);
static SOFTWARE_RECORD: Mutex<Option<Failure>> = Mutex::new(None);
static GL_RECORD: Mutex<Option<Failure>> = Mutex::new(None);
static LLVMPIPE_RECORD: Mutex<Option<Failure>> = Mutex::new(None);

/// A way's failure, known in this process: the system API's first one is kept (the card's, the
/// one View → Draw with explains), OpenGL's as it comes.
fn set_failed(way: Option<Way>, why: Why, record: Option<Failure>) {
    match way {
        Some(Way::OpenGl) => {
            if let Ok(mut f) = GL_FAILED_WHY.lock() {
                *f = Some(why);
            }
        }
        Some(Way::Llvmpipe) => {
            if let Ok(mut f) = LLVMPIPE_FAILED_WHY.lock() {
                *f = Some(why);
            }
        }
        _ => {
            if let Ok(mut f) = GPU_FAILED.lock() {
                f.get_or_insert(why);
            }
        }
    }
    if let (Some(way), Some(record)) = (way, record)
        && let Ok(mut r) = way.record().lock()
    {
        *r = Some(record);
    }
}

/// For View → Draw with's note: why the system's API doesn't draw here, if it failed.
#[cfg(gpu)]
pub fn gpu_failed() -> Option<Why> {
    GPU_FAILED.lock().ok().and_then(|f| *f)
}

/// For View → Draw with's note: why OpenGL can't draw MDM here, if it can't.
#[cfg(gpu)]
pub fn gl_failed() -> Option<Why> {
    GL_FAILED_WHY.lock().ok().and_then(|f| *f)
}

/// For View → Draw with's note: why Mesa's llvmpipe can't draw here, if it can't (#476; Windows,
/// where it draws).
#[cfg(windows)]
// Read by View → Draw with, which a build without wgpu (Windows 7's) doesn't have.
#[cfg_attr(not(gpu), allow(dead_code))]
pub fn llvmpipe_failed() -> Option<Why> {
    LLVMPIPE_FAILED_WHY.lock().ok().and_then(|f| *f)
}

/// Mesa's `opengl32.dll` in the data folder, once downloaded (`mdm_tools::mesa`, #476): None
/// elsewhere than Windows, and before.
pub fn mesa_dll() -> Option<PathBuf> {
    if !LLVMPIPE_HERE {
        return None;
    }
    mdm_tools::tools_dir()
        .and_then(|d| mdm_tools::mesa::installed(&d))
        .map(|i| i.exe)
}

/// The installed Mesa's version, for its failure's "drivers" (another Mesa installed tries it
/// again, as a driver update does a card's way).
fn mesa_version() -> Option<String> {
    let dir = mdm_tools::tools_dir()?;
    mdm_tools::mesa::installed(&dir).map(|i| format!("Mesa {}", i.version))
}

/// The system's API's file `name` in the data folder (`direct3d-failed.txt`,
/// `vulkan-starting`…). None where there is no such API.
fn file(name: &str) -> Option<PathBuf> {
    let key = GPU?.key();
    mdm_ipc::data_dir().map(|d| d.join(format!("{key}-{name}")))
}

/// Is this way passed over this start? It failed here before, and isn't tried again yet
/// ([`verdict`]). A start that left its marker behind ended before its first frame: that becomes
/// its failure.
fn failed_before(way: Way) -> bool {
    let Some((starting, failed)) = way.files() else {
        return false;
    };
    let name = way.name();
    let left = starting.exists();
    if left
        && already_noted(
            read_failure(way, &failed).as_ref(),
            modified(&starting).unwrap_or_else(unix_now),
        )
    {
        let _ = std::fs::remove_file(&starting);
    } else if left {
        let why = format!("the last start with {name} ended before its first frame");
        tracing::warn!("{name}: {why}; passed over");
        // What the marker knew of that start: when, on which adapter and driver.
        let mut f = Failure::new(Why::EndedEarly, &why);
        f.adapter = None;
        f.driver = None;
        f.when = modified(&starting).unwrap_or(f.when);
        f.at_login = false;
        if let Ok(text) = std::fs::read_to_string(&starting) {
            f.fields(&text);
        }
        remember(way, f);
        let _ = std::fs::remove_file(&starting);
    }
    let Some(f) = read_failure(way, &failed) else {
        return false;
    };
    // A start that couldn't start just after a lost card (an older MDM remembered it: #1974):
    // the driver resetting, not this way failing here. Forgotten, so its count starts afresh.
    if after_loss(f.why, f.when, &losses()) {
        tracing::info!(
            "{name} failed here before ({:?}: {}), tried again: it failed just after the graphics card was lost (its driver resetting)",
            f.why,
            f.details
        );
        forget(&[way]);
        return false;
    }
    let now = unix_now();
    // Tried again, drew, and failed no more for a month: forgotten.
    if f.drew.is_some_and(|d| now.saturating_sub(d) >= FINE_FOR) {
        tracing::info!("{name} drew without failing for 30 days: its failure is forgotten");
        forget(&[way]);
        return false;
    }
    let drivers = f.drivers.as_ref().and(drivers(way));
    let said = f.said(now);
    match verdict(&f, now, drivers.as_deref()) {
        Verdict::Pass(_) => {
            tracing::info!("{name} failed here before ({:?}: {said})", f.why);
            set_failed(Some(way), f.why, Some(f));
            true
        }
        Verdict::Retry(again) => {
            let because = match again {
                Retry::Drivers => format!(
                    "the graphics drivers changed: {} then, {} now",
                    f.drivers.as_deref().unwrap_or("?"),
                    drivers.as_deref().unwrap_or("?")
                ),
                Retry::Time => "its time to be passed over is up".into(),
                Retry::Login => "that start was a busy login's".into(),
                Retry::Busy => "the processors were saturated in that start".into(),
                Retry::Drawing => "it drew when tried again".into(),
            };
            tracing::info!(
                "{name} failed here before ({:?}: {}), tried again: {because}",
                f.why,
                f.details
            );
            if let Ok(mut r) = RETRIED.lock() {
                r[way.index()] = true;
            }
            false
        }
    }
}

/// Is the start whose marker (written at `started`) was left behind the one that failure `f` is
/// from? A crash or a freeze inside the driver before the first frame leaves the marker, and the
/// crash report's window remembers it too, with its reason: one failure, counted once.
fn already_noted(f: Option<&Failure>, started: u64) -> bool {
    f.is_some_and(|f| {
        matches!(f.why, Why::CrashedInDriver | Why::FrozeInDriver) && f.when >= started
    })
}

/// When a file was last written (seconds since 1970).
fn modified(path: &std::path::Path) -> Option<u64> {
    let t = std::fs::metadata(path).ok()?.modified().ok()?;
    t.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

/// The clock, in seconds since 1970.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// This way's failure file, read (an older file's time is when it was written).
fn read_failure(way: Way, failed: &std::path::Path) -> Option<Failure> {
    let text = std::fs::read_to_string(failed).ok()?;
    let older = if way == Way::OpenGl {
        Why::TooOld
    } else {
        Why::Other
    };
    Some(Failure::read(
        &text,
        older,
        modified(failed).unwrap_or_else(unix_now),
    ))
}

/// This way couldn't draw here: remembered with its reason, in the data folder and in this
/// process (View → Draw with's notes).
fn remember_failure(way: Way, why: Why, details: &str) {
    remember(way, Failure::new(why, details));
}

/// A failure remembered: a way tried again that failed again counts one more time in a row
/// (and waits twice as long), unless the drivers changed since (a new start of the count).
fn remember(way: Way, mut f: Failure) {
    let before = way
        .files()
        .and_then(|(_, failed)| read_failure(way, &failed));
    if f.drivers.is_none() {
        f.drivers = drivers(way);
    }
    f.tries = match &before {
        Some(b) if b.drivers.is_some() && f.drivers.is_some() && b.drivers != f.drivers => 1,
        Some(b) => {
            f.early = b.early;
            b.tries.saturating_add(1)
        }
        None => 1,
    };
    if let Some((_, file)) = way.files() {
        let _ = std::fs::write(file, f.text());
    }
    if matches!(way, Way::OpenGl | Way::Llvmpipe) {
        set_failed(Some(way), f.why, Some(f));
    } else if let Ok(mut r) = way.record().lock() {
        *r = Some(f);
    }
}

/// The system's API chosen again (View → Draw with): its next start is tried, on the card and
/// on its software renderer.
#[cfg(gpu)]
pub fn forget_failure() {
    if let Ok(mut f) = GPU_FAILED.lock() {
        *f = None;
    }
    forget(&[Way::Card, Way::Software]);
}

/// View → Draw with → Software chosen (again, #2729): its software renderers are tried at the
/// next start though they failed here before (each one's next failure is remembered again).
#[cfg(gpu)]
pub fn forget_software_failure() {
    if let Ok(mut f) = LLVMPIPE_FAILED_WHY.lock() {
        *f = None;
    }
    forget(&[Way::Software, Way::Llvmpipe]);
}

fn forget(ways: &[Way]) {
    for &way in ways {
        if let Some((starting, failed)) = way.files() {
            let _ = std::fs::remove_file(starting);
            let _ = std::fs::remove_file(failed);
        }
        if let Ok(mut r) = way.record().lock() {
            *r = None;
        }
    }
}

/// The ways tried again this start though they failed here before ([`failed_before`]), by
/// [`Way::index`]: one that draws its first frame is forgotten ([`frame_done`]).
static RETRIED: Mutex<[bool; 4]> = Mutex::new([false; 4]);

/// The watched way this try draws with (see [`run`]), for its marker and its first frame.
static TRYING: Mutex<Option<Way>> = Mutex::new(None);

/// The adapter this start draws on, and its driver, once known ([`started`]): a failure in this
/// start is remembered with them.
static ADAPTER: Mutex<Option<(String, Option<String>)>> = Mutex::new(None);

/// MDM started with the session (#226): set by main before the plan.
static AT_LOGIN: AtomicBool = AtomicBool::new(false);

/// MDM was started with the session (its startup entry): the first minutes of such a start are
/// the computer's ([`crate::crash::LOGIN_GRACE`], #1126, #1154).
pub fn started_with_session(at_login: bool) {
    AT_LOGIN.store(at_login, Ordering::Relaxed);
}

/// This start is one with the session, in its first minutes: a busy computer's (#1205).
fn in_login_rush() -> bool {
    AT_LOGIN.load(Ordering::Relaxed) && since_start() < crate::crash::LOGIN_GRACE.as_millis()
}

/// The way that drew its first frame: tried again after it failed here, it is forgotten; one
/// whose failure comes after the first frame (a freeze or a crash inside OpenGL's driver, the card
/// lost twice) is kept as drawing again until it has drawn for [`FINE_FOR`] without failing.
fn drew_again() {
    let Some(way) = TRYING.lock().ok().and_then(|t| *t) else {
        return;
    };
    let retried = RETRIED.lock().is_ok_and(|r| r[way.index()]);
    let Some((_, failed)) = way.files().filter(|_| retried) else {
        return;
    };
    let Some(mut f) = read_failure(way, &failed) else {
        return;
    };
    let name = way.name();
    if matches!(
        f.why,
        Why::FrozeInDriver | Why::CrashedInDriver | Why::LostTwice
    ) {
        if f.drew.is_none() {
            f.drew = Some(unix_now());
            let _ = std::fs::write(&failed, f.text());
            tracing::info!(
                "{name} drew its first frame again: its failure ({:?}) is forgotten after 30 days without another",
                f.why
            );
        }
    } else {
        tracing::info!(
            "{name} drew its first frame again: its failure ({:?}) is forgotten",
            f.why
        );
        forget(&[way]);
    }
}

/// A watched start's marker learns this start's adapter and driver, and whether the session
/// started it, so a start that ends before its first frame is remembered with them.
fn mark_adapter(adapter: &str, driver: Option<&str>) {
    if let Ok(mut a) = ADAPTER.lock() {
        *a = Some((adapter.to_owned(), driver.map(str::to_owned)));
    }
    let Some(way) = TRYING.lock().ok().and_then(|t| *t) else {
        return;
    };
    let Some((starting, _)) = way.files().filter(|(s, _)| s.exists()) else {
        return;
    };
    let mut f = Failure::new(Why::EndedEarly, "");
    f.drivers = DRIVERS.get().and_then(|_| drivers(way));
    let text = f.text();
    // Only its fields (the marker's own time is when the start began).
    let fields = text.lines().skip(2).filter(|l| !l.starts_with("when="));
    let _ = std::fs::write(starting, fields.collect::<Vec<_>>().join("\n"));
}

// ---- When a way that failed is tried again (#1205) ------------------------------------------

/// A day, in seconds.
const DAY: u64 = 86_400;

/// A way tried again that drew, and failed no more for this long, is forgotten (for a failure
/// after the first frame: a freeze or a crash inside OpenGL's driver, the card lost twice).
const FINE_FOR: u64 = 30 * DAY;

/// A way's failure, as its file remembers it: its reason's key, its details, then a field a
/// line (`when=`, `tries=`, `login=1`, `adapter=`, `driver=`, `drivers=`, `drew=`,
/// `early=`). An older
/// file has the first two only (or one line of details); its time is when it was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub why: Why,
    /// For the log and the crash reports.
    pub details: String,
    /// When (seconds since 1970).
    pub when: u64,
    /// How many starts in a row it failed: each try again that fails adds one.
    pub tries: u32,
    /// It came in the first minutes of a start with the session (a busy login, #1154).
    pub at_login: bool,
    /// A first frame late while the processors were saturated most of the time it waited for it
    /// ([`FirstFrameWatch::busy`]): another program's work, more likely than the API's.
    pub busy: bool,
    /// The adapter it failed on, and its driver, when known ("NVIDIA GeForce RTX 4060 Laptop
    /// GPU", "32.0.15.6224"; OpenGL's GL_RENDERER and GL_VERSION).
    pub adapter: Option<String>,
    pub driver: Option<String>,
    /// This computer's graphics drivers then ([`drivers`]): another list now is a driver update
    /// or another card, and the way is tried again.
    pub drivers: Option<String>,
    /// Tried again, it drew its first frame then (a failure that comes after it: see
    /// [`drew_again`]).
    pub drew: Option<u64>,
    /// The card, passed over with OpenGL too, was tried early then ([`early_retry`]): once in a
    /// row of failures.
    pub early: Option<u64>,
}

impl Failure {
    /// A failure now, in this start.
    fn new(why: Why, details: &str) -> Failure {
        let (adapter, driver) = ADAPTER
            .lock()
            .ok()
            .and_then(|a| a.clone())
            .map_or((None, None), |(a, d)| (Some(a), d));
        Failure {
            why,
            details: details.to_owned(),
            when: unix_now(),
            tries: 1,
            at_login: in_login_rush(),
            busy: false,
            adapter,
            driver,
            drivers: None,
            drew: None,
            early: None,
        }
    }

    /// A failure file's text; `older`: the reason of a file from before reasons were written,
    /// `modified`: when it was written.
    fn read(text: &str, older: Why, modified: u64) -> Failure {
        let (why, rest) = Why::read(text, older);
        let mut f = Failure {
            why,
            details: String::new(),
            when: modified,
            tries: 1,
            at_login: false,
            busy: false,
            adapter: None,
            driver: None,
            drivers: None,
            drew: None,
            early: None,
        };
        f.details = f.fields(rest).join(" ");
        f
    }

    /// Takes the fields of `text`'s lines; the other lines are returned (the details).
    fn fields<'a>(&mut self, text: &'a str) -> Vec<&'a str> {
        let mut rest = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let value = |v: &str| Some(v.trim().to_owned()).filter(|v| !v.is_empty());
            match line.split_once('=') {
                Some(("when", v)) => self.when = v.trim().parse().unwrap_or(self.when),
                Some(("tries", v)) => self.tries = v.trim().parse().unwrap_or(1).max(1),
                Some(("login", v)) => self.at_login = v.trim() == "1",
                Some(("busy", v)) => self.busy = v.trim() == "1",
                Some(("adapter", v)) => self.adapter = value(v),
                Some(("driver", v)) => self.driver = value(v),
                Some(("drivers", v)) => self.drivers = value(v),
                Some(("drew", v)) => self.drew = v.trim().parse().ok(),
                Some(("early", v)) => self.early = v.trim().parse().ok(),
                _ => rest.push(line),
            }
        }
        rest
    }

    /// Its file's text (an older MDM reads its first two lines as before).
    fn text(&self) -> String {
        let one_line = |s: &str| s.replace(['\r', '\n'], " ");
        let mut s = format!(
            "{}\n{}\nwhen={}\ntries={}",
            self.why.key(),
            one_line(&self.details),
            self.when,
            self.tries
        );
        if self.at_login {
            s.push_str("\nlogin=1");
        }
        if self.busy {
            s.push_str("\nbusy=1");
        }
        for (key, value) in [
            ("adapter", &self.adapter),
            ("driver", &self.driver),
            ("drivers", &self.drivers),
        ] {
            if let Some(v) = value {
                s.push_str(&format!("\n{key}={}", one_line(v)));
            }
        }
        if let Some(d) = self.drew {
            s.push_str(&format!("\ndrew={d}"));
        }
        if let Some(e) = self.early {
            s.push_str(&format!("\nearly={e}"));
        }
        s
    }

    /// Its words for the log and the crash reports: the details, when, on what, and when it is
    /// tried again ("… (on 2026-11-13, NVIDIA GeForce RTX 4060 Laptop GPU, driver 32.0.15.6224;
    /// tried again from 2026-11-20, or after a driver update)").
    fn said(&self, now: u64) -> String {
        let mut on = vec![format!("on {}", day(self.when))];
        if let Some(a) = &self.adapter {
            on.push(match &self.driver {
                Some(d) => format!("{a}, driver {d}"),
                None => a.clone(),
            });
        }
        if self.at_login {
            on.push("just after the session started".into());
        }
        if self.busy {
            on.push("while the processors were busy".into());
        }
        if self.tries > 1 {
            on.push(format!("{} starts in a row", self.tries));
        }
        let again = match verdict(self, now, None) {
            Verdict::Pass(a) if a.next_start => "tried again at the next start".into(),
            Verdict::Pass(Again {
                at: Some(at),
                on_update,
                ..
            }) => format!(
                "tried again from {}{}",
                day(at),
                if on_update {
                    ", or after a driver update"
                } else {
                    ""
                }
            ),
            Verdict::Pass(Again {
                on_update: true, ..
            }) => "tried again after a driver update".into(),
            Verdict::Pass(_) => "tried again when chosen in View → Draw with".into(),
            Verdict::Retry(_) => "tried again at the next start".into(),
        };
        format!("{} ({}; {again})", self.details, on.join(", "))
    }
}

/// A date for the log and the crash reports (UTC): `2026-11-13`.
fn day(secs: u64) -> String {
    chrono::DateTime::from_timestamp(secs.min(i64::MAX as u64) as i64, 0)
        .map_or_else(|| secs.to_string(), |d| d.format("%Y-%m-%d").to_string())
}

/// How long after its last failure the card is tried early ([`early_retry`]): past the evening
/// that broke it, by the next day's first start.
const EARLY: u64 = 6 * 3_600;

/// When the card, passed over for `card`, is tried early because OpenGL is passed over too, for
/// `gl`: only software drawing is left then, which costs the processor on every frame (a user's
/// game stuttered, #2729), while one display failure can make both fail on a good card. Once in a
/// row of failures (`card.early`): a card that really fails costs one more failed start, then
/// waits as [`wait`] says. A card that can't start at all isn't tried early.
fn early_retry(card: &Failure, gl: &Failure) -> Option<u64> {
    let passing = matches!(
        card.why,
        Why::NoFirstFrame
            | Why::EndedEarly
            | Why::LostTwice
            | Why::FrozeInDriver
            | Why::CrashedInDriver
    );
    (passing && card.early.is_none()).then(|| card.when.max(gl.when).saturating_add(EARLY))
}

/// The card and OpenGL are both passed over: is the card tried in this start all the same
/// ([`early_retry`])? Noted in its failure's file, so it happens once.
fn card_tried_early() -> bool {
    let now = unix_now();
    let record = |way: Way| way.record().lock().ok()?.clone();
    let (Some(mut card), Some(gl)) = (record(Way::Card), record(Way::OpenGl)) else {
        return false;
    };
    let Some((_, failed)) = Way::Card
        .files()
        .filter(|_| early_retry(&card, &gl).is_some_and(|at| now >= at))
    else {
        return false;
    };
    card.early = Some(now);
    // Not noted, it would be tried at every start.
    if let Err(e) = std::fs::write(&failed, card.text()) {
        tracing::warn!("{} isn't tried early: {e}", Way::Card.name());
        return false;
    }
    tracing::info!(
        "{} tried again early, once: OpenGL failed here too, and only software drawing is left",
        Way::Card.name()
    );
    if let Ok(mut f) = GPU_FAILED.lock() {
        *f = None;
    }
    if let Ok(mut r) = Way::Card.record().lock() {
        *r = None;
    }
    if let Ok(mut r) = RETRIED.lock() {
        r[Way::Card.index()] = true;
    }
    true
}

/// How long a way that failed for this reason is passed over, at its `tries`th failure in a row:
/// twice as long at each try again that fails, up to a limit. None: until a driver update (or
/// another card), or until it is chosen again.
///
/// - No first frame in time, a start that ended before it, the card lost twice: a week, up to
///   three months. These can be passing (a busy computer, #1205; a shutdown or a kill while MDM
///   started; a driver reset), and a try again costs one slow or failed start: once a week at
///   most, then rarer.
/// - Can't start (no adapter, another error) and a freeze or a crash inside the driver: a
///   month, up to half a year. A start that can't start costs nothing (the next way starts at
///   once, in the same start), but its cause rarely goes without a driver change; a freeze or a
///   crash inside the driver (#847's cards, #1659's) costs a frozen or lost window and its report
///   each time.
/// - Too old (OpenGL older than 3.0, #835): never by time. The version a driver says doesn't
///   change without a driver change, which tries it again.
pub fn wait(why: Why, tries: u32) -> Option<u64> {
    let (first, most) = match why {
        Why::NoFirstFrame | Why::EndedEarly | Why::LostTwice => (7 * DAY, 90 * DAY),
        Why::NoAdapter | Why::Other | Why::FrozeInDriver | Why::CrashedInDriver => {
            (30 * DAY, 180 * DAY)
        }
        Why::TooOld => return None,
    };
    let doubled = first.saturating_mul(1u64 << tries.saturating_sub(1).min(16));
    Some(doubled.min(most))
}

/// When a way passed over is tried again (View → Draw with's note, the crash reports).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Again {
    /// Remembered since (seconds since 1970).
    pub since: u64,
    /// Tried again from then (seconds since 1970); None: not by time ([`wait`]).
    pub at: Option<u64>,
    /// ... or after a driver update (the drivers then are known).
    pub on_update: bool,
    /// At the next start (a busy login's first frame, or its time is up).
    pub next_start: bool,
}

/// Why a way that failed here is tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    /// The graphics drivers changed since (an update, another card).
    Drivers,
    /// Its time to be passed over is up ([`wait`]).
    Time,
    /// Its first frame was late in the first minutes of a start with the session, once: the busy
    /// login's, more likely than the API's.
    Login,
    /// Its first frame was late while the processors were saturated, once: the other programs'
    /// work, more likely than the API's.
    Busy,
    /// Tried again, it drew its first frame; its failure comes after that ([`drew_again`]).
    Drawing,
}

/// What a start does with a way that failed here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Passed over, until then.
    Pass(Again),
    /// Tried again.
    Retry(Retry),
}

/// What a start does with failure `f` at `now` (seconds since 1970), with this computer's
/// graphics drivers `drivers` ([`drivers`], None when unknown): tried again after a driver
/// update or another card, once it has waited ([`wait`]), or, for a first frame late in the
/// first minutes of a start with the session or while the processors were saturated, at the
/// next start a few minutes later (the start again that follows at once still passes over it).
/// A failure remembered more than a day ahead of the clock (the clock was wrong then, or was set
/// back since) has waited.
pub fn verdict(f: &Failure, now: u64, drivers: Option<&str>) -> Verdict {
    if f.drew.is_some() {
        return Verdict::Retry(Retry::Drawing);
    }
    if let (Some(then), Some(now_drivers)) = (f.drivers.as_deref(), drivers)
        && then != now_drivers
    {
        return Verdict::Retry(Retry::Drivers);
    }
    // A busy computer's late first frame, the first in a row: a few minutes on, the busy moment
    // has likely passed. A second in a row counts as any failure.
    let passing = f.why == Why::NoFirstFrame && (f.at_login || f.busy) && f.tries <= 1;
    let at = if passing {
        Some(f.when.saturating_add(crate::crash::LOGIN_GRACE.as_secs()))
    } else {
        wait(f.why, f.tries).map(|w| f.when.saturating_add(w))
    };
    if let Some(at) = at
        && (now >= at || f.when > now.saturating_add(DAY))
    {
        return Verdict::Retry(match (passing, f.at_login) {
            (false, _) => Retry::Time,
            (true, true) => Retry::Login,
            (true, false) => Retry::Busy,
        });
    }
    Verdict::Pass(Again {
        since: f.when,
        at,
        on_update: f.drivers.is_some(),
        next_start: passing,
    })
}

/// For View → Draw with's note: when the system's API's failure (the card's, else its software
/// renderer's) is tried again.
#[cfg(gpu)]
pub fn gpu_again() -> Option<Again> {
    again(Way::Card).or_else(|| again(Way::Software))
}

/// For View → Draw with's note: when OpenGL's failure is tried again.
#[cfg(gpu)]
pub fn gl_again() -> Option<Again> {
    again(Way::OpenGl)
}

#[cfg(gpu)]
fn again(way: Way) -> Option<Again> {
    let f = way.record().lock().ok()?.clone()?;
    // The card's early try, while OpenGL is passed over too.
    let early = (way == Way::Card)
        .then(|| Way::OpenGl.record().lock().ok()?.clone())
        .flatten()
        .and_then(|gl| early_retry(&f, &gl));
    Some(match verdict(&f, unix_now(), None) {
        Verdict::Pass(a) => Again {
            at: a.at.map(|at| early.map_or(at, |e| at.min(e))),
            ..a
        },
        // Its time came while MDM runs.
        Verdict::Retry(_) => Again {
            since: f.when,
            at: None,
            on_update: f.drivers.is_some(),
            next_start: true,
        },
    })
}

// ---- This computer's graphics drivers ---------------------------------------------------------

/// The graphics drivers (name, version, software), read once on a thread of its own.
static DRIVERS: OnceLock<Option<Vec<(String, String, bool)>>> = OnceLock::new();
static PROBING: AtomicBool = AtomicBool::new(false);

/// This computer's graphics drivers are read on a thread of their own, for a failure to be
/// remembered with (a watched start's, [`run`]).
fn read_drivers_soon() {
    if PROBING.swap(true, Ordering::Relaxed) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("graphics drivers".into())
        .spawn(|| {
            let _ = DRIVERS.set(system_drivers());
        });
    if spawned.is_err() {
        let _ = DRIVERS.set(None);
    }
}

/// This computer's graphics drivers for `way`, as one line ("NVIDIA GeForce RTX 4060 Laptop GPU
/// 32.0.15.6224; Intel(R) UHD Graphics 32.0.101.6078"): the cards' for the card and for OpenGL
/// (a card's driver brings its OpenGL), the software renderers' for the software renderer. Waits
/// 2 s at most for them (a driver stuck elsewhere doesn't hold MDM here); None when unknown.
fn drivers(way: Way) -> Option<String> {
    // Mesa's llvmpipe draws with no driver of the computer's: its own version stands for one.
    if way == Way::Llvmpipe {
        return mesa_version();
    }
    read_drivers_soon();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let all = loop {
        if let Some(d) = DRIVERS.get() {
            break d.as_ref()?;
        }
        if std::time::Instant::now() >= until {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let software = way == Way::Software;
    let mut list: Vec<String> = all
        .iter()
        .filter(|(_, _, s)| *s == software)
        .map(|(name, version, _)| format!("{name} {version}").trim().to_owned())
        .collect();
    list.sort();
    list.dedup();
    (!list.is_empty()).then(|| list.join("; "))
}

/// The system's graphics drivers: Windows' adapters and their drivers' versions (DXGI, as
/// Direct3D 12 sees them); Linux's Vulkan drivers (their manifests, which a driver's update
/// writes anew) and NVIDIA's version; macOS's own build (Metal's drivers come with macOS).
fn system_drivers() -> Option<Vec<(String, String, bool)>> {
    #[cfg(windows)]
    {
        crate::win32::graphics_drivers()
    }
    #[cfg(unix)]
    {
        crate::unix::graphics_drivers()
    }
    #[cfg(not(any(windows, unix)))]
    {
        None
    }
}

// ---- An OpenGL that can't draw MDM (#835, #847) ----------------------------------------------

/// What an OpenGL driver says it is (glow's `version()`, read from `GL_VERSION`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlVersion {
    pub major: u32,
    pub minor: u32,
    /// OpenGL ES.
    pub embedded: bool,
}

/// Why this OpenGL can't draw MDM, if it can't: one rule per line, so the policy can widen
/// (`windows`: on Windows, given apart so each system's rules are tested everywhere).
///
/// - Windows, OpenGL older than 3.0 (#835: Intel's first HD Graphics, OpenGL 2.1, drew the
///   windows as garbage, and Direct3D 12 on WARP drew them right). Linux and macOS keep it:
///   no report there, and their old drivers (Mesa's) aren't the same code.
pub fn gl_unfit(v: GlVersion, windows: bool) -> Option<String> {
    let name = if v.embedded { "OpenGL ES" } else { "OpenGL" };
    if windows && (v.major, v.minor) < (3, 0) {
        return Some(format!("{name} {}.{} is older than 3.0", v.major, v.minor));
    }
    None
}

/// OpenGL chosen again (View → Draw with): its next start is tried, and checked again; Mesa's
/// llvmpipe too (it is OpenGL).
#[cfg(gpu)]
pub fn forget_gl_failure() {
    for why in [&GL_FAILED_WHY, &LLVMPIPE_FAILED_WHY] {
        if let Ok(mut f) = why.lock() {
            *f = None;
        }
    }
    forget(&[Way::OpenGl, Way::Llvmpipe]);
}

/// OpenGL's failure is known in this process (remembered, or found in this start).
fn gl_known_failed() -> bool {
    GL_FAILED_WHY.lock().is_ok_and(|w| w.is_some())
}

/// Mesa's llvmpipe was just installed (#476; Windows, where it draws): a failure of another
/// one's is forgotten, and the next start tries it.
#[cfg(windows)]
pub fn forget_llvmpipe_failure() {
    if let Ok(mut f) = LLVMPIPE_FAILED_WHY.lock() {
        *f = None;
    }
    forget(&[Way::Llvmpipe]);
}

/// Where a frozen window thread's stack (its frames' modules, top first) shows it stuck inside
/// OpenGL's driver, as the freeze reports of #847 show it: above the program's own code, Windows'
/// OpenGL (`opengl32.dll`, whose `wglSwapBuffers` shows a frame) or a card maker's OpenGL driver
/// (Intel's `ig*icd*.dll`, NVIDIA's `nvoglv*.dll`, AMD's `atio6axx.dll` / `atioglxx.dll`). Its
/// module's name, if so. Below the program's code, `opengl32.dll` is in every OpenGL window's
/// message handling: a freeze in MDM's own code isn't one. `testing` (`MDM_TEST_GL_STALL` or
/// `MDM_TEST_GL_CRASH` in a test copy, its name): the program's own code counts, its stall or
/// crash standing for a driver's, and the test's name for the driver's.
pub fn gl_driver_frame<'a>(
    modules: impl IntoIterator<Item = Option<&'a str>>,
    testing: Option<&str>,
) -> Option<String> {
    let driver = |m: &str| {
        let m = m.to_ascii_lowercase();
        m == "opengl32.dll"
            // Mesa's (#476: llvmpipe, its driver and LLVM in this one DLL beside its opengl32.dll).
            || m == "libgallium_wgl.dll"
            || (m.starts_with("ig") && m.contains("icd") && m.ends_with(".dll"))
            || m.starts_with("nvoglv")
            || m.starts_with("atio6axx")
            || m.starts_with("atioglxx")
    };
    for m in modules.into_iter().flatten() {
        if driver(m) {
            return Some(m.to_owned());
        }
        // The program's own code (its .exe): what is below it isn't where the window is stuck.
        if m.to_ascii_lowercase().ends_with(".exe") {
            return testing.map(str::to_owned);
        }
    }
    None
}

/// Where a crashed thread's stack (its frames' modules, top first; a frame of no known module
/// skipped) shows MDM crashed inside OpenGL's driver, in a session that drew with OpenGL (#1659):
/// as a frozen window's ([`gl_driver_frame`]: #1658's thread all in Intel's `ig9icd64.dll`,
/// #1759's in AMD's `atio6axx.dll`), or on a thread of Direct3D 11's own with nothing of the
/// program's on it. A laptop with two graphics chips shows OpenGL's frames on the other chip
/// through Direct3D 11, and NVIDIA's driver crashed there (#1205, #1939: `d3d11.dll` the thread's
/// only known frame); MDM itself never draws with Direct3D 11, so a `d3d11.dll` thread under
/// OpenGL is the driver's. One with the program's code (its .exe) anywhere on it is the
/// program's: not counted. Its module's name, if so; `testing` as for [`gl_driver_frame`].
pub fn gl_crash_frame<'a>(
    modules: impl IntoIterator<Item = Option<&'a str>>,
    testing: Option<&str>,
) -> Option<String> {
    let known: Vec<&str> = modules.into_iter().flatten().collect();
    let exe = |m: &&str| m.to_ascii_lowercase().ends_with(".exe");
    if let Some(&first) = known.first()
        && first.eq_ignore_ascii_case("d3d11.dll")
        && !known.iter().any(exe)
    {
        return Some(first.to_owned());
    }
    gl_driver_frame(known.into_iter().map(Some), testing)
}

/// MDM crashed inside OpenGL's driver (the crash report's window read it from the crash's stack,
/// [`gl_crash_frame`]): remembered, so the next starts draw with the system's API on its software
/// renderer when the card has none (#1659). Windows only ([`WATCH_GL`]). `llvmpipe`: the session
/// drew with Mesa's llvmpipe ([`drew_with_llvmpipe`]), whose failure is remembered instead (WARP
/// draws next, #476).
pub fn remember_gl_crashed(module: &str, llvmpipe: bool) {
    if !WATCH_GL {
        return;
    }
    let (way, name) = gl_way(llvmpipe);
    let details = format!("MDM crashed inside {module} as {name} drew");
    tracing::warn!("{name} can't draw MDM here: {details}; passed over from the next start");
    remember_failure(way, Why::CrashedInDriver, &details);
}

/// The window froze inside OpenGL's driver (the crash report's window read it from the freeze's
/// stack, [`gl_driver_frame`]): remembered, so the next starts draw with the system's API on its
/// software renderer when the card has none (#847). Windows only ([`WATCH_GL`]). `llvmpipe` as
/// for [`remember_gl_crashed`].
pub fn remember_gl_froze(module: &str, seconds: u64, llvmpipe: bool) {
    if !WATCH_GL {
        return;
    }
    let (way, name) = gl_way(llvmpipe);
    let details = format!("the window froze for {seconds} s inside {module} as {name} drew");
    tracing::warn!("{name} can't draw MDM here: {details}; passed over from the next start");
    remember_failure(way, Why::FrozeInDriver, &details);
}

/// Where a frozen window thread's stack (its frames' modules, top first) shows it stuck inside
/// Direct3D 12 or a card maker's Direct3D 12 driver, as #847's reports show it (#807: the
/// window thread in Intel's `igd12um64xel.dll` under `D3D12Core.dll`, wgpu freeing a buffer): above
/// the program's own code, `d3d12.dll`, `d3d12core.dll` or `dxgi.dll`, NVIDIA's `nvwgf2um*.dll`,
/// AMD's `amdxc*.dll` or Intel's `igd12um*.dll`. Its module's name, if so. Below the program's
/// code they don't count (a window's message handling), and neither does WARP's `d3d10warp.dll`:
/// a software renderer has no other card to move to.
pub fn d3d_driver_frame<'a>(modules: impl IntoIterator<Item = Option<&'a str>>) -> Option<String> {
    let driver = |m: &str| {
        let m = m.to_ascii_lowercase();
        m == "d3d12.dll" || m == "d3d12core.dll" || m == "dxgi.dll" || d3d_maker_driver(&m)
    };
    for m in modules.into_iter().flatten() {
        if driver(m) {
            return Some(m.to_owned());
        }
        if m.to_ascii_lowercase().ends_with(".exe") {
            return None;
        }
    }
    None
}

/// Where a frozen window thread's stack (its frames' modules and functions, top first) shows it in
/// wgpu's own wait for the graphics card, which leaves no driver module for [`d3d_driver_frame`]
/// to see. #3345's window thread waited on a Direct3D 12 fence for the card to finish earlier
/// work, #562's for the window's next image: only `ntdll.dll` and `KERNELBASE.dll` (Windows' wait
/// functions) stood above the program's code. What tells such a wait from one of MDM's own (a
/// lock, a sleep, a channel) is the program's function that called Windows: one of wgpu's Direct3D
/// 12 waits ([`dx12_wait`]). So this needs the functions' names, which a release's report has once
/// its symbols are fetched. Another module above the program's code (another program's hook), or
/// another function first, isn't it. Said for the failure's details, if so.
pub fn d3d_wait_frame<'a>(
    frames: impl IntoIterator<Item = (Option<&'a str>, Option<&'a str>)>,
) -> Option<String> {
    let mut waiting = false;
    for (module, function) in frames {
        let module = module?.to_ascii_lowercase();
        if matches!(
            module.as_str(),
            "ntdll.dll" | "kernelbase.dll" | "kernel32.dll"
        ) {
            waiting = true;
            continue;
        }
        if !waiting || !module.ends_with(".exe") {
            return None;
        }
        let function = function?;
        // Windows' function called through its Rust binding, where that isn't inlined.
        // platform-calls-ok: a function's name in a report is compared, nothing is called
        if function.starts_with("windows::") || function.starts_with("windows_core::") {
            continue;
        }
        return dx12_wait(function).then(|| "wgpu's wait for the graphics card".to_owned());
    }
    None
}

/// Is `function` (as a report names it) one of wgpu-hal's Direct3D 12 functions that wait for the
/// card? `Device::wait` (a fence), `SwapChain::wait` (the window's next image, inlined into
/// `acquire_texture`), `wait_for_present_queue_idle` (inlined into `configure` and
/// `unconfigure`) and the queue's `wait_for_idle`. A release's names are its generic callers':
/// `wgpu_hal::dynamic::device::impl$0::wait<wgpu_hal::dx12::Device>()` (#3345).
fn dx12_wait(function: &str) -> bool {
    // A report's names end in `()` or in their arguments, which say nothing of the function.
    let function = function.split('(').next().unwrap_or(function);
    if !(function.starts_with("wgpu_hal::") || function.starts_with("<wgpu_hal::dx12::"))
        || !function.contains("wgpu_hal::dx12::")
    {
        return false;
    }
    // The name without its generic arguments, then its last part. A name that begins with `<`
    // (`<wgpu_hal::dx12::Device as wgpu_hal::Device>::wait`) has its function after them.
    let name = match function.find('<') {
        Some(at) if at > 0 => &function[..at],
        _ => function,
    };
    matches!(
        name.rsplit("::").next(),
        Some(
            "wait"
                | "acquire_texture"
                | "configure"
                | "unconfigure"
                | "wait_for_present_queue_idle"
                | "wait_for_idle"
        )
    )
}

/// Where a crashed thread's stack (its frames' modules, top first; None: a frame of no known
/// module) shows MDM crashed inside a card maker's Direct3D 12 driver (#3292: `nvwgf2umx.dll`
/// under `D3D12Core.dll` and `dxgi.dll`, as a frame was shown): NVIDIA's `nvwgf2um*.dll`, AMD's
/// `amdxc*.dll` or Intel's `igd12um*.dll` above the program's own code, or on a thread of the
/// driver's own. Its module's name, if so.
///
/// Stricter than a freeze's ([`d3d_driver_frame`]), as other programs' hooks crash there too:
/// overlays and recorders put their code between MDM, Direct3D and the driver (#2926: Bandicam's
/// `bdcam64.dll`). Everything above the program's code must be the driver's, Direct3D's or
/// Windows' own; any other module makes the crash that module's, and so may a frame of no known
/// module, unless the driver itself jumped there. Direct3D's code alone, without the driver,
/// doesn't count.
pub fn d3d_crash_frame<'a>(modules: impl IntoIterator<Item = Option<&'a str>>) -> Option<String> {
    let mut driver: Option<String> = None;
    let mut unknown = false;
    for m in modules {
        let Some(m) = m else {
            unknown = true;
            continue;
        };
        let name = m.to_ascii_lowercase();
        if d3d_maker_driver(&name) {
            driver.get_or_insert_with(|| m.to_owned());
        } else if name.ends_with(".exe") {
            break;
        } else if (unknown && driver.is_none()) || !beside_d3d_driver(&name) {
            return None;
        }
    }
    driver
}

/// Is `module` (lower case) a card maker's Direct3D 12 driver?
fn d3d_maker_driver(module: &str) -> bool {
    ["nvwgf2um", "amdxc", "igd12um"]
        .iter()
        .any(|d| module.starts_with(d))
}

/// Modules (lower case) that stand on a Direct3D 12 driver's stack without being another
/// program's: Direct3D itself, Windows' runtime, and the makers' shader compilers and memory
/// managers.
fn beside_d3d_driver(module: &str) -> bool {
    matches!(
        module,
        "d3d12.dll"
            | "d3d12core.dll"
            | "dxgi.dll"
            | "ntdll.dll"
            | "kernelbase.dll"
            | "kernel32.dll"
            | "ucrtbase.dll"
            | "msvcrt.dll"
            | "msvcp_win.dll"
            | "win32u.dll"
            | "gdi32.dll"
            | "gdi32full.dll"
            | "user32.dll"
            | "nvgpucomp64.dll"
            | "igc64.dll"
            | "igdgmm64.dll"
    )
}

/// The window froze inside Direct3D 12's driver on a graphics card, or waiting for the card (the
/// crash report's window read it from the freeze's stack, [`d3d_driver_frame`],
/// [`d3d_wait_frame`]): remembered as for OpenGL's
/// ([`remember_gl_froze`]), so the next starts draw with OpenGL, and Direct3D 12 is tried again
/// as [`wait`] says or after a driver update (#847). Windows only.
pub fn remember_d3d_froze(place: &str, seconds: u64) {
    if !cfg!(windows) {
        return;
    }
    let name = Way::Card.name();
    let details = format!("the window froze for {seconds} s inside {place} as {name} drew");
    tracing::warn!("{name} can't draw MDM here: {details}; passed over from the next start");
    remember_failure(Way::Card, Why::FrozeInDriver, &details);
}

/// MDM crashed inside the card maker's Direct3D 12 driver (the crash report's window read it from
/// the crash's stack, [`d3d_crash_frame`]): remembered as a freeze there ([`remember_d3d_froze`]),
/// so the next starts draw with OpenGL (#3292). Windows only.
pub fn remember_d3d_crashed(module: &str) {
    if !cfg!(windows) {
        return;
    }
    let name = Way::Card.name();
    let details = format!("MDM crashed inside {module} as {name} drew");
    tracing::warn!("{name} can't draw MDM here: {details}; passed over from the next start");
    remember_failure(Way::Card, Why::CrashedInDriver, &details);
}

/// `MDM_TEST_SOFTWARE_CARD=1` in an off-screen test copy: a software renderer counts as a graphics
/// card, for the crash report's window too (a freeze waiting for WARP, noted as a card's).
pub fn software_card_testing() -> bool {
    testing("MDM_TEST_SOFTWARE_CARD")
}

/// The way an OpenGL session's failure is remembered for, and its name.
fn gl_way(llvmpipe: bool) -> (Way, &'static str) {
    if llvmpipe {
        (Way::Llvmpipe, LLVMPIPE_NAME)
    } else {
        (Way::OpenGl, "OpenGL")
    }
}

/// `MDM_TEST_GL_STALL=1` (off-screen test copies): once, a few seconds after the first frame
/// drawn with OpenGL, the window stalls past the freeze watchdog's limit, as in a driver's
/// present (#847's freezes), and the crash report's window takes it for one.
fn stall_test() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if !testing("MDM_TEST_GL_STALL")
        || ACTIVE.get() != Some(&Api::OpenGl)
        || !DRAWN.load(Ordering::Relaxed)
        || since_start() < 5000
        || DONE.swap(true, Ordering::Relaxed)
    {
        return;
    }
    tracing::info!("testing: the window stalls 12 s while OpenGL draws");
    std::thread::sleep(std::time::Duration::from_secs(12));
}

/// `MDM_TEST_GL_CRASH=1` in an off-screen test copy of a debug build: MDM crashes once while
/// OpenGL draws ([`crash_test`]), and the crash report's window takes that crash for one inside
/// OpenGL's driver ([`gl_crash_frame`], #1659). Never in a release build, whatever the
/// environment says.
pub fn gl_crash_testing() -> bool {
    cfg!(debug_assertions) && testing("MDM_TEST_GL_CRASH")
}

/// [`gl_crash_testing`]: a few seconds after the first frame drawn with OpenGL, MDM crashes with
/// an access violation, as #1658's driver did. Windows only: elsewhere OpenGL's failures aren't
/// remembered ([`WATCH_GL`]), so there is nothing for it to test.
fn crash_test() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if !WATCH_GL
        || !gl_crash_testing()
        || ACTIVE.get() != Some(&Api::OpenGl)
        || !DRAWN.load(Ordering::Relaxed)
        || since_start() < 5000
        || DONE.swap(true, Ordering::Relaxed)
    {
        return;
    }
    tracing::warn!("testing: MDM crashes while OpenGL draws");
    // WATCH_GL is Windows' only (above): no other system gets here.
    #[cfg(windows)]
    crate::win32::crash_now();
}

/// The version OpenGL says it is; `MDM_TEST_GL_VERSION=2.1` in off-screen test copies, as an old
/// card's driver says.
fn gl_version(gl: &eframe::glow::Context) -> GlVersion {
    use eframe::glow::HasContext as _;
    let v = gl.version();
    let real = GlVersion {
        major: v.major,
        minor: v.minor,
        embedded: v.is_embedded,
    };
    let test = std::env::var("MDM_TEST_GL_VERSION")
        .ok()
        .filter(|_| crate::offscreen())
        .and_then(|t| {
            let (major, minor) = t.trim().split_once('.')?;
            Some(GlVersion {
                major: major.parse().ok()?,
                minor: minor.parse().ok()?,
                embedded: false,
            })
        });
    if let Some(t) = test {
        tracing::info!(
            "testing: OpenGL {}.{} says it is {}.{}",
            real.major,
            real.minor,
            t.major,
            t.minor
        );
    }
    test.unwrap_or(real)
}

/// A start with OpenGL: when it can't draw MDM ([`gl_unfit`]) and that wasn't known yet, it is
/// remembered and MDM starts again without it (as after a start that drew nothing: the next
/// start's plan passes over it). Known already, OpenGL draws as the last way, the others having
/// failed, and goes on: the windows always open. `checked`: the plan's `gl_checked`.
fn check_gl(gl: &eframe::glow::Context, checked: bool, driver: &str) {
    let Some(why) = gl_unfit(gl_version(gl), cfg!(windows)) else {
        return;
    };
    let known = GL_FAILED_WHY.lock().is_ok_and(|u| u.is_some());
    if known || !checked || GPU.is_none() {
        tracing::warn!("{why}: it may draw MDM wrong, but nothing else could start");
        return;
    }
    let details = format!("{why} ({driver})");
    remember_failure(Way::OpenGl, Why::TooOld, &details);
    // Remembered as this reason, not as a start that ended before its first frame.
    if let Some((starting, _)) = Way::OpenGl.files() {
        let _ = std::fs::remove_file(starting);
    }
    #[cfg(gpu)]
    start_again(&format!("OpenGL can't draw MDM here: {details}"));
}

/// A test's failure asked for (`name`=1), honoured only by off-screen test copies.
fn testing(name: &str) -> bool {
    crate::offscreen() && std::env::var_os(name).is_some_and(|v| v == "1")
}

/// MDM_TEST_SLOW_START=<ms> (off-screen test copies): making the app takes that much longer, as
/// on a slow computer just after it starts (#280, the first frame's clock).
pub fn test_slow_start() {
    let ms = std::env::var("MDM_TEST_SLOW_START")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|_| crate::offscreen());
    if let Some(ms) = ms {
        tracing::info!("testing: making the app {ms} ms slower");
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// The start of every main-window pass: the system's API's device checked (see `gpu::poll`).
/// The pass itself is MDM's own work, not the API's (see [`FirstFrameClock`]).
pub fn frame_begin(ctx: &egui::Context) {
    pace(ctx);
    own_work_begin();
    #[cfg(gpu)]
    gpu::poll();
    stall_test();
    crash_test();
}

/// The longest a new window waits for the graphics card to finish MDM's earlier work, from the
/// first pass it waited in: a card that stays busy longer (one whose work never seems to end,
/// a frame always in flight) gets the window all the same, as before #3345.
const NEW_WINDOW_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Since when a new window has been waiting for the graphics card ([`window_may_open`]).
static NEW_WINDOW_SINCE: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// Whether window `vid` may be shown in this pass (#3345). A window that is open already always
/// may. A new one is made inside the pass that first shows it, and wgpu makes its surface only
/// once the graphics card has finished all of MDM's work sent to it, waiting without a time
/// limit: a card held up by its driver or by another program (#3345: 8 s and more on a GTX 1650)
/// froze the window thread meanwhile. So a new window waits, pass after pass, until the card has
/// finished the work sent to it before (asked without waiting, `gpu::earlier_work_busy`), and
/// opens then; the passes meanwhile stay short. At most [`NEW_WINDOW_WAIT`] from the first pass
/// it waited in.
pub fn window_may_open(ctx: &egui::Context, vid: egui::ViewportId) -> bool {
    let open = ctx.input_for(egui::ViewportId::ROOT, |i| {
        i.raw.viewports.contains_key(&vid)
    });
    #[cfg(gpu)]
    let busy = !open && !ctx.embed_viewports() && gpu::earlier_work_busy();
    #[cfg(not(gpu))]
    let busy = false;
    let mut since = NEW_WINDOW_SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let waited = since.map(|s| s.elapsed());
    let may = may_open(busy, waited);
    match (may, waited) {
        (false, None) => {
            tracing::info!("a new window waits for the graphics card to finish MDM's work");
            *since = Some(std::time::Instant::now());
        }
        (true, Some(w)) if !open => {
            if busy {
                tracing::warn!(
                    "a new window opens though the graphics card is still busy after {} ms",
                    w.as_millis()
                );
            } else {
                tracing::info!(
                    "a new window opens: the graphics card finished after {} ms",
                    w.as_millis()
                );
            }
            *since = None;
        }
        _ => {}
    }
    #[cfg(gpu)]
    if may && !open {
        gpu::end_wait();
    }
    if !may {
        // Looked at again soon; each pass meanwhile is short.
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
    may
}

/// [`window_may_open`]'s rule: a new window opens unless the card is `busy` and it hasn't
/// `waited` [`NEW_WINDOW_WAIT`] yet.
fn may_open(busy: bool, waited: Option<std::time::Duration>) -> bool {
    !busy || waited.is_some_and(|w| w >= NEW_WINDOW_WAIT)
}

/// wgpu presents without waiting for the refresh, and MDM paces its frames (see [`Swaps`]).
static PACED: AtomicBool = AtomicBool::new(false);

/// OpenGL's windows swap as [`swap_waits`] says, through [`GlHooks`] (see [`Swaps`]).
static GL_HOOKED: AtomicBool = AtomicBool::new(false);

/// wgpu presents without waiting for the refresh once MDM paces the frames: its surface takes
/// the present mode from the app's frame, which the first pass has (none while the app is made).
pub fn present_unpaced(frame: &mut eframe::Frame) {
    #[cfg(gpu)]
    if PACED.load(Ordering::Relaxed)
        && let Some(mut config) = frame.wgpu_surface_config()
        && config.present_mode != eframe::wgpu::PresentMode::AutoNoVsync
    {
        config.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
        frame.set_wgpu_surface_config(config);
    }
    #[cfg(not(gpu))]
    let _ = frame;
}

/// The shortest time between two frames when MDM paces them: 60 a second, as the screen would.
const FRAME_PACE: std::time::Duration = std::time::Duration::from_micros(16_667);

/// Which of MDM's windows wait for the screen's refresh when they swap (vsync).
///
/// Every window of MDM (the main window, its dialogs, progress windows, menus) draws in one pass
/// of the main window, each ending with its own swap. Linux on X11 and XWayland, with Mesa
/// (Intel, AMD, llvmpipe, VMware) as with NVIDIA: with vsync on every window, each swap could
/// wait for a refresh of its own, so a pass with a dialog and a menu open could take three
/// refreshes, and a swap to a window the compositor wasn't showing (minimized, covered, behind a
/// dialog) waited for the compositor's slow timer instead, about a second under XWayland. Under
/// XWayland with NVIDIA a key typed showed 1 to 2 seconds later (#1025); with Mesa the main
/// window lagged as it was moved and the download dialog didn't answer clicks, and Mesa's
/// `vblank_mode=0` (no window waits) made it rare (#347).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Swaps {
    /// The graphics API's own choice: Windows, macOS, and Wayland (where winit paces the frames
    /// by the compositor's frame callbacks and eframe never waits in a swap).
    Own,
    /// X11 (Xorg): only the main window waits, while it is shown (it doesn't tear, and a pass
    /// waits one refresh at most); every other window swaps at once. MDM paces the frames
    /// itself while the main window doesn't wait ([`pace`]).
    MainOnly,
    /// XWayland: no window waits, since the compositor may not be showing any one of them (MDM
    /// can't tell a covered window there), and MDM paces the frames itself. The compositor draws
    /// every window there, so they don't tear.
    NoneWait,
}

/// How MDM's windows swap on this system (see [`Swaps`]).
fn swaps() -> Swaps {
    // Linux: X11 and XWayland. Wayland, Windows and macOS keep the graphics API's own choice.
    #[cfg(target_os = "linux")]
    if !crate::unix::on_wayland() {
        return if crate::unix::on_xwayland() {
            Swaps::NoneWait
        } else {
            Swaps::MainOnly
        };
    }
    Swaps::Own
}

/// Whether a window's next swap waits for the screen's refresh (OpenGL: eframe asks before each
/// swap, [`GlHooks`]). `main`: the main window; `shown`: neither minimized nor covered, as far
/// as the system says; `vsync`: what eframe gave every window.
fn swap_waits(swaps: Swaps, main: bool, shown: bool, vsync: bool) -> bool {
    match swaps {
        Swaps::Own => vsync,
        Swaps::MainOnly => vsync && main && shown,
        Swaps::NoneWait => false,
    }
}

/// A window is shown unless the system says it's minimized or covered.
fn shown(info: &egui::ViewportInfo) -> bool {
    info.visible() != Some(false)
}

/// OpenGL's hooks in eframe: each window's swap interval, chosen before each of its swaps
/// ([`swap_waits`]), and the paints that failed ([`gl_paint_failed`]).
struct GlHooks(Swaps);

impl eframe::ViewportHooks for GlHooks {
    fn swap_waits_for_vsync(
        &self,
        viewport: egui::ViewportId,
        info: &egui::ViewportInfo,
        vsync: bool,
    ) -> bool {
        swap_waits(
            self.0,
            viewport == egui::ViewportId::ROOT,
            shown(info),
            vsync,
        )
    }

    fn gl_paint_failed(
        &self,
        viewport: egui::ViewportId,
        error: &str,
        in_a_row: u32,
        failing_for: std::time::Duration,
    ) {
        gl_paint_failed(
            viewport == egui::ViewportId::ROOT,
            error,
            in_a_row,
            failing_for,
        );
    }
}

// ---- An OpenGL that stops drawing (#1448) ---------------------------------------------------

/// When a graphics device (Direct3D's, Vulkan's, Metal's; OpenGL's context) is lost twice this
/// close together, its way counts as failing.
const LOST_AGAIN_WITHIN: std::time::Duration = std::time::Duration::from_secs(600);

/// Is a loss now (`now`, seconds since 1970) the second within [`LOST_AGAIN_WITHIN`], the last one
/// at `last`?
fn lost_again(last: Option<u64>, now: u64) -> bool {
    last.is_some_and(|t| now.saturating_sub(t) < LOST_AGAIN_WITHIN.as_secs())
}

/// When OpenGL last stopped drawing (its time inside), in the data folder.
const GL_LOST: &str = "opengl-lost";

/// When the system's API's device was last lost (its time inside): `direct3d-lost`...
const GPU_LOST: &str = "lost";

/// When the graphics card was last lost here (seconds since 1970), as the system's API and
/// OpenGL each noted it (the first of two close together).
fn losses() -> [Option<u64>; 2] {
    let read = |f: Option<PathBuf>| {
        f.and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| t.trim().parse::<u64>().ok())
    };
    [
        read(file(GPU_LOST)),
        read(mdm_ipc::data_dir().map(|d| d.join(GL_LOST))),
    ]
}

/// Did a way fail for `why` at `at` (seconds since 1970) just after the graphics card was lost
/// (`losses`: when, [`losses`])? Within [`LOST_AGAIN_WITHIN`] of a loss, a way that can't start
/// (no adapter, another error starting) is the driver still resetting or being updated, not this
/// way failing here: MDM starts again at once after a loss, and #1974's Direct3D 12 found only
/// WARP then, its Radeon not yet, and OpenGL only Windows' own 1.1. Such a failure isn't
/// remembered (the next start tries it again), and an older MDM's is forgotten. Every other
/// reason keeps its rules: a crash or a freeze inside a driver (#1659), a first frame that
/// doesn't come, a start that ends before it, the card lost twice, an OpenGL too old (these
/// start MDM again, which a passing reset would keep doing).
fn after_loss(why: Why, at: u64, losses: &[Option<u64>]) -> bool {
    matches!(why, Why::NoAdapter | Why::Other)
        && losses
            .iter()
            .flatten()
            .any(|&t| t <= at && at - t < LOST_AGAIN_WITHIN.as_secs())
}

/// `MDM_TEST_NO_HARDWARE=after-loss` in an off-screen test copy of a debug build: no card's
/// driver in a start just after a lost card (`/show renderer-lost`), as while its driver resets
/// (#1974); the starts after drawing on the card again.
#[cfg(gpu)]
fn reset_testing() -> bool {
    cfg!(debug_assertions)
        && crate::offscreen()
        && std::env::var_os("MDM_TEST_NO_HARDWARE").is_some_and(|v| v == "after-loss")
        && after_loss(Why::NoAdapter, unix_now(), &losses())
}

/// Has a window's OpenGL stopped drawing for good? A paint that fails now and then is passing
/// (#1448's Intel driver failed `wglMakeCurrent` as a window closed: eframe skips that paint and
/// paints again 100 ms later); one that keeps failing is a lost device (a driver reset or update),
/// which OpenGL doesn't come back from. The main window sooner (nothing of MDM draws without
/// it), a dialog later (one being closed or hidden can fail a few times).
fn gl_lost(main: bool, in_a_row: u32, failing_for: std::time::Duration) -> bool {
    let (times, secs) = if main { (5, 2) } else { (10, 5) };
    in_a_row >= times && failing_for >= std::time::Duration::from_secs(secs)
}

/// eframe couldn't paint a window with OpenGL (its context couldn't be made current on it, it
/// has no surface, or its frame couldn't be shown): logged by eframe; once it is lost
/// ([`gl_lost`]), MDM starts again, as after a lost graphics card; a second loss within 10
/// minutes is remembered (Windows, [`WATCH_GL`]: the next starts draw with Direct3D 12 on the
/// card or on WARP), and elsewhere, or where OpenGL already draws as the last way, MDM goes on as
/// it can rather than start again and again.
fn gl_paint_failed(main: bool, error: &str, in_a_row: u32, failing_for: std::time::Duration) {
    static LOST: AtomicBool = AtomicBool::new(false);
    if !gl_lost(main, in_a_row, failing_for) || LOST.swap(true, Ordering::Relaxed) {
        return;
    }
    let window = if main { "the main window" } else { "a window" };
    let why = format!(
        "OpenGL couldn't draw {window} for {} s ({in_a_row} paints in a row: {error})",
        failing_for.as_secs()
    );
    let now = unix_now();
    let file = mdm_ipc::data_dir().map(|d| d.join(GL_LOST));
    let last = file
        .as_ref()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| t.trim().parse::<u64>().ok());
    if lost_again(last, now) {
        let details = format!("{why}, twice within 10 minutes");
        // Elsewhere OpenGL stays the next start's way; and OpenGL that already draws as the last
        // way (known to fail here, nothing else started) would draw again: no start again.
        let known = GL_FAILED_WHY.lock().is_ok_and(|u| u.is_some());
        // Mesa's llvmpipe drew (#476): its own failure, and WARP draws next.
        if llvmpipe() {
            tracing::warn!(
                "{LLVMPIPE_NAME} can't draw MDM here: {details}; passed over from the next start"
            );
            remember_failure(Way::Llvmpipe, Why::LostTwice, &details);
            start_again(&why);
        }
        if !WATCH_GL || known {
            tracing::error!("{details}: not started again (it would draw with OpenGL again)");
            return;
        }
        tracing::warn!("OpenGL can't draw MDM here: {details}; passed over from the next start");
        remember_failure(Way::OpenGl, Why::LostTwice, &details);
    } else if let Some(f) = &file {
        let _ = std::fs::write(f, now.to_string());
    }
    start_again(&why);
}

/// End this copy and start MDM again: the new one waits for this one to be gone (as after
/// an update), and draws as the failure markers now say.
pub fn start_again(why: &str) -> ! {
    tracing::warn!("{why}: starting MDM again");
    // The downloads aren't the window's: those running go on in the next copy (#2278). Each
    // resumes from its last saved state; the list said them stopped at the next start before.
    crate::interrupted::note_running();
    // The AppImage file itself on Linux (this program sits in its temporary mount).
    #[cfg(windows)]
    let program = std::env::current_exe().ok();
    #[cfg(unix)]
    let program = crate::unix::program();
    let started = program.and_then(|exe| {
        std::process::Command::new(exe)
            .arg(crate::update::UPDATED)
            // An override would bring the same failure back.
            .env_remove("MDM_RENDERER")
            .spawn()
            .ok()
    });
    if started.is_none() {
        tracing::error!("MDM couldn't start again");
    }
    crate::crash::clean_exit();
    // The window thread may be stuck in the driver: end at once, without unwinding.
    #[cfg(windows)]
    crate::win32::end_process(std::process::id());
    #[cfg(unix)]
    crate::unix::end_process(std::process::id());
    std::process::exit(1);
}

/// Once the app is made and its driver is known: whether MDM paces the frames, and the log says
/// so. OpenGL's windows swap through [`GlHooks`] (installed by [`configure`]); wgpu's present
/// mode is one for every window, so none waits on X11 and XWayland, from the first pass
/// ([`present_unpaced`]).
fn pacing_known(cc: &eframe::CreationContext<'_>) {
    let swaps = swaps();
    if swaps == Swaps::Own {
        return;
    }
    #[cfg(target_os = "linux")]
    let gl_vendor = cc.gl.as_deref().map(crate::unix::gl_vendor);
    #[cfg(not(target_os = "linux"))]
    let gl_vendor: Option<String> = None;
    #[cfg(gpu)]
    let gpu_vendor = cc
        .wgpu_render_state
        .as_ref()
        .map(|rs| gpu::vendor_name(&rs.adapter.get_info()));
    #[cfg(not(gpu))]
    let gpu_vendor: Option<String> = None;
    let vendor = gl_vendor.or(gpu_vendor).unwrap_or_default();
    let gl = cc.gl.is_some();
    PACED.store(!gl, Ordering::Relaxed);
    let at_most = (1.0 / FRAME_PACE.as_secs_f64()).round();
    let system = if swaps == Swaps::NoneWait {
        "XWayland"
    } else {
        "X11"
    };
    if gl && swaps == Swaps::MainOnly {
        tracing::info!(
            "frame pacing ({vendor}, {system}): only the main window waits for the screen's refresh, while it's shown; while it isn't, MDM spaces the frames itself, {at_most} a second at most"
        );
    } else {
        tracing::info!(
            "frame pacing ({vendor}, {system}): frames don't wait for the screen's refresh; MDM spaces them itself, {at_most} a second at most"
        );
    }
}

/// While MDM paces the frames: the next waits until [`FRAME_PACE`] has passed since the last
/// began (a pass only runs when there is something to draw: an idle window waits as before).
/// With OpenGL, that is while the main window's swap doesn't wait for the refresh.
fn pace(ctx: &egui::Context) {
    use std::cell::Cell;
    use std::time::Instant;
    thread_local! {
        static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    let paced = PACED.load(Ordering::Relaxed)
        || GL_HOOKED.load(Ordering::Relaxed)
            && !swap_waits(swaps(), true, ctx.input(|i| shown(i.viewport())), true);
    if !paced {
        return;
    }
    LAST.with(|last| {
        if let Some(wait) = last.get().and_then(|t| FRAME_PACE.checked_sub(t.elapsed())) {
            std::thread::sleep(wait);
        }
        last.set(Some(Instant::now()));
    });
}

/// The first frame was drawn (presented).
static DRAWN: AtomicBool = AtomicBool::new(false);

/// The end of every main-window pass. Once a frame has been completed before this one (egui's
/// frame count, not its passes: a first frame can run two), the first was drawn: a watched
/// start made it.
pub fn frame_done(ctx: &egui::Context) {
    own_work_end();
    if DRAWN.load(Ordering::Relaxed) || ctx.cumulative_frame_nr() == 0 {
        return;
    }
    // MDM_TEST_NO_FIRST_FRAME=1 (off-screen test copies): a first frame that never comes (the
    // watchdog's check); `opengl`, `direct3d`, `vulkan`, `metal`: only when that API draws.
    let never = std::env::var("MDM_TEST_NO_FIRST_FRAME")
        .ok()
        .filter(|_| crate::offscreen());
    let drawing = |n: &str| match n.trim() {
        "llvmpipe" => llvmpipe(),
        n => !llvmpipe() && ACTIVE.get().is_some_and(|a| a.key() == n),
    };
    if never.as_deref() == Some("1") || never.as_deref().is_some_and(drawing) {
        return;
    }
    DRAWN.store(true, Ordering::Relaxed);
    // From now on the window's thread reads no file (#1292): fonts are read beside it.
    crate::diskwatch::first_frame();
    crate::theme::beside::start(ctx);
    // The helpers' status, read beside the window, repaints it as it comes (helperstatus.rs).
    crate::helperstatus::shared().set_wake(ctx);
    let api = clock_counted().map_or(String::new(), |d| {
        format!(" ({} ms of it counted for the API)", d.as_millis())
    });
    tracing::info!("first frame drawn, {} ms after start{api}", since_start());
    // The start's markers, and the failure of a way tried again that drew (#1205): files,
    // written beside the window's thread (#1292).
    crate::launch::spawn("renderer files", || {
        for (starting, _) in [Way::Card, Way::Software, Way::OpenGl, Way::Llvmpipe]
            .into_iter()
            .filter_map(Way::files)
        {
            let _ = std::fs::remove_file(starting);
        }
        drew_again();
    });
}

// ---- The first frame's clock ----------------------------------------------------------------

/// How long a watched start has been the graphics API's to bring its first frame: the time from
/// the start of [`run`] to the first frame, less MDM's own work meanwhile (making the app:
/// loading the list, the fonts, the icons; and its passes' logic and layout), which isn't the
/// API's. A slow computer just after it starts can spend more than [`FIRST_FRAME_WITHIN`] there
/// alone, and that was counted as Direct3D drawing no first frame: MDM started again with OpenGL
/// and kept it (#280).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct FirstFrameClock {
    /// Counted before the stretch now running.
    counted: std::time::Duration,
    /// Since when it runs; None while MDM's own work pauses it.
    since: Option<std::time::Instant>,
}

impl FirstFrameClock {
    // Only wgpu's ways are watched (none on Android, which draws with OpenGL ES alone).
    #[cfg(any(gpu, test))]
    fn started(now: std::time::Instant) -> Self {
        FirstFrameClock {
            counted: std::time::Duration::ZERO,
            since: Some(now),
        }
    }

    /// MDM's own work begins: not counted.
    fn pause(&mut self, now: std::time::Instant) {
        if let Some(since) = self.since.take() {
            self.counted += now.saturating_duration_since(since);
        }
    }

    /// MDM's own work is done: the API's turn again.
    fn resume(&mut self, now: std::time::Instant) {
        self.since.get_or_insert(now);
    }

    fn counted(&self, now: std::time::Instant) -> std::time::Duration {
        self.counted
            + self.since.map_or(std::time::Duration::ZERO, |s| {
                now.saturating_duration_since(s)
            })
    }
}

/// The watched start's clock (None when no start is watched).
static CLOCK: Mutex<Option<FirstFrameClock>> = Mutex::new(None);

fn with_clock<R>(f: impl FnOnce(&mut FirstFrameClock, std::time::Instant) -> R) -> Option<R> {
    let mut c = CLOCK.lock().ok()?;
    let now = std::time::Instant::now();
    c.as_mut().map(|c| f(c, now))
}

/// MDM's own work begins (the app being made, a pass's logic and layout): the first-frame clock
/// stops until [`own_work_end`].
pub fn own_work_begin() {
    if !DRAWN.load(Ordering::Relaxed) {
        with_clock(|c, now| c.pause(now));
    }
}

/// MDM's own work is done: the first-frame clock runs again.
pub fn own_work_end() {
    if !DRAWN.load(Ordering::Relaxed) {
        with_clock(|c, now| c.resume(now));
    }
}

/// The time counted for the API so far (a watched start only).
fn clock_counted() -> Option<std::time::Duration> {
    with_clock(|c, now| c.counted(now))
}

/// The processors are saturated when at least this share of their time is busy: the window's
/// thread then waits its turn behind other programs' work, and the API's calls take many times
/// longer than on an idle computer (measured with a release build on a 16-thread processor and
/// an RTX 4060: 0.4 s idle, 0.8–1.3 s beside 16 busy threads, 1.6–5 s beside 32, 4 to more than
/// 10 s beside 64, where Direct3D 12, OpenGL and WARP were passed over for a week).
#[cfg(gpu)]
const SATURATED: f64 = 0.9;

/// While the processors are saturated, the API's time counts this much less toward
/// [`FIRST_FRAME_WITHIN`]: a minute of a saturated computer counts as 10 s. A driver stuck in its
/// first present on an idle computer is still caught within 10 s; on a saturated one, within a
/// minute.
#[cfg(gpu)]
const SATURATED_COUNTS_A: u32 = 6;

/// How busy the processors were between two readings of their counters (idle time, all time:
/// [`processor_times`]), from 0 to 1. None when unknown (no reading, or no time passed).
#[cfg(gpu)]
fn busy_between(before: (u64, u64), after: (u64, u64)) -> Option<f64> {
    let idle = after.0.checked_sub(before.0)?;
    let all = after.1.checked_sub(before.1)?;
    (all > 0).then(|| 1.0 - idle.min(all) as f64 / all as f64)
}

/// The watch over a start's first frame: the API's time ([`FirstFrameClock`]) as the watch
/// sees it grow, each stretch weighed by how busy the processors were meanwhile.
#[cfg(gpu)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct FirstFrameWatch {
    /// The API's time at the last look.
    counted: std::time::Duration,
    /// What of it passed with the processors saturated.
    saturated: std::time::Duration,
}

#[cfg(gpu)]
impl FirstFrameWatch {
    /// A look: the API's time is `counted` now, and the processors were `busy` since the last
    /// look (None: unknown, counted in full).
    fn look(&mut self, counted: std::time::Duration, busy: Option<f64>) {
        let more = counted.saturating_sub(self.counted);
        self.counted = self.counted.max(counted);
        if busy.is_some_and(|b| b >= SATURATED) {
            self.saturated += more;
        }
    }

    /// What of the API's time counts toward [`FIRST_FRAME_WITHIN`].
    fn weighed(&self) -> std::time::Duration {
        self.counted.saturating_sub(self.saturated) + self.saturated / SATURATED_COUNTS_A
    }

    /// The first frame is late: MDM starts again the next way.
    fn late(&self) -> bool {
        self.weighed() >= FIRST_FRAME_WITHIN
    }

    /// The processors were saturated for most of the API's time: a late first frame is then
    /// the busy computer's more likely than the API's ([`Failure::busy`]).
    fn busy(&self) -> bool {
        !self.saturated.is_zero() && self.saturated * 2 >= self.counted
    }
}

/// The processors' idle time and all their time so far (summed over every processor, in the
/// system's own unit), for how busy they are ([`busy_between`]). None where it can't be read.
#[cfg(gpu)]
fn processor_times() -> Option<(u64, u64)> {
    #[cfg(windows)]
    return crate::win32::processor_times();
    #[cfg(unix)]
    return crate::unix::processor_times();
    // wgpu is built for Windows, Linux and macOS only (build.rs).
    #[cfg(not(any(windows, unix)))]
    None
}

// ---- What draws now ---------------------------------------------------------------------------

static START: OnceLock<std::time::Instant> = OnceLock::new();

/// The program started (first thing in `main`).
pub fn mark_start() {
    let _ = START.set(std::time::Instant::now());
}

fn since_start() -> u128 {
    START.get().map_or(0, |s| s.elapsed().as_millis())
}

/// What draws now (set once the window started), for View → Draw with.
static ACTIVE: OnceLock<Api> = OnceLock::new();

#[cfg(gpu)]
pub fn active() -> Option<Api> {
    ACTIVE.get().copied()
}

/// Why a start with the system's API failed, from eframe's error: no adapter or surface for it
/// (no driver, `VK_ICD_FILENAMES` pointing at nothing, only a software renderer when a card was
/// wanted), or something else.
fn why_failed(e: &eframe::Error) -> Why {
    #[cfg(gpu)]
    {
        use eframe::egui_wgpu::WgpuError;
        if let eframe::Error::Wgpu(
            WgpuError::CustomNativeAdapterSelectionError(_)
            | WgpuError::RequestAdapterError(_)
            | WgpuError::CreateSurfaceError(_),
        ) = e
        {
            return Why::NoAdapter;
        }
    }
    let _ = e;
    Why::Other
}

/// What draws now is a software renderer (WARP, lavapipe), for View → Draw with.
#[cfg(gpu)]
static SOFTWARE: AtomicBool = AtomicBool::new(false);

#[cfg(gpu)]
pub fn software() -> bool {
    SOFTWARE.load(Ordering::Relaxed)
}

/// Whether the windows are drawn on the processor: Direct3D 12 on WARP or Vulkan on lavapipe
/// ([`software`]), or a software OpenGL (Mesa's llvmpipe or softpipe, Windows' own "GDI
/// Generic"), as its adapter's name says. A frame costs a good part of a core there (#476,
/// #2637), so the list redraws less often while downloads run (app.rs).
pub fn on_processor() -> bool {
    #[cfg(gpu)]
    if software() {
        return true;
    }
    ADAPTER
        .lock()
        .ok()
        .and_then(|a| a.as_ref().map(|(name, _)| software_gl(name)))
        .unwrap_or(false)
}

/// A software OpenGL's renderer name ([`on_processor`]).
fn software_gl(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("llvmpipe") || n.contains("softpipe") || n.contains("gdi generic")
}

/// Whether a way of drawing has started in this process (the app was made): false after
/// [`run`] means none could, every way of the plan failed to start.
static DREW: AtomicBool = AtomicBool::new(false);

/// Whether a way of drawing started in this process ([`DREW`]). Asked on Windows only (lib.rs's
/// message box when nothing could draw).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn drew() -> bool {
    DREW.load(Ordering::Relaxed)
}

/// Mesa's llvmpipe draws now (#476), for View → Draw with.
static LLVMPIPE: AtomicBool = AtomicBool::new(false);

pub fn llvmpipe() -> bool {
    LLVMPIPE.load(Ordering::Relaxed)
}

/// Run eframe's window with each way of the plan until one starts. `options` makes the window's
/// options (each try needs its own); `creator` makes the app, once (a try that fails before
/// that leaves it for the next). Returns the last try's result.
pub fn run<A: eframe::App + 'static>(
    name: &str,
    plan: &Plan,
    options: impl Fn() -> eframe::NativeOptions,
    creator: impl FnOnce(&eframe::CreationContext<'_>) -> A,
) -> eframe::Result {
    // Windows: the window winit makes with the event loop (eframe's, made on this thread at the
    // first try) is made off the screens, not at the main screen's top left (win32.rs).
    #[cfg(windows)]
    let _off_screen = crate::win32::EventTargetOffScreen::install();
    let creator = std::rc::Rc::new(std::cell::RefCell::new(Some(creator)));
    ASKED_SOFTWARE.store(
        matches!(
            plan.because,
            Because::Software | Because::SoftwareSwitch | Because::SoftwareFailed
        ),
        Ordering::Relaxed,
    );
    let mut result = Ok(());
    let mut instead: Option<String> = None;
    // Windows' own OpenGL was tried in this start (and loaded: Mesa's can't take its place now).
    let mut gl_tried = false;
    for &attempt in &plan.attempts {
        // Windows 7's build (#2651): OpenGL failed before llvmpipe in this start. Mesa's llvmpipe
        // draws from a fresh start, which now passes over OpenGL (its failure is remembered); a
        // failure not remembered (just after a lost card) would only come back, so nothing more.
        if attempt == Attempt::Llvmpipe && gl_tried && GL_ONLY_WITH_LLVMPIPE {
            if gl_known_failed() {
                start_again("OpenGL didn't start: Mesa's llvmpipe draws from a fresh start");
            }
            break;
        }
        // A watched start (see `watchable`): marked until its first frame (one that ends before
        // is remembered at the next start), which must come in time, or MDM starts again the
        // next way.
        let watched = Way::of(attempt).filter(|_| plan.watch.contains(&attempt));
        if let Some((starting, _)) = watched.and_then(Way::files) {
            let _ = std::fs::write(starting, "");
            // Its failure would be remembered with this computer's drivers (#1205).
            read_drivers_soon();
        }
        if let Ok(mut t) = TRYING.lock() {
            *t = watched;
        }
        #[cfg(gpu)]
        {
            let this_try = gpu::next_try();
            // Its own clock (none for a way not watched: a failed one's isn't carried over).
            if let Ok(mut c) = CLOCK.lock() {
                *c = watched.map(|_| FirstFrameClock::started(std::time::Instant::now()));
            }
            if let Some(way) = watched {
                gpu::watch_first_frame(way, this_try);
            }
        }
        // Mesa's llvmpipe: its OpenGL loaded in place of Windows' own, before eframe looks for
        // one; one that can't be is this way's failure, and the next way draws (#476).
        if attempt == Attempt::Llvmpipe
            && let Err(e) = load_llvmpipe()
        {
            let why = format!("{} didn't start: {e}", attempt.name());
            tracing::warn!("{why}");
            if let Some(way) = watched {
                remember_failure(way, Why::NoAdapter, &e);
                if let Some((starting, _)) = way.files() {
                    let _ = std::fs::remove_file(starting);
                }
            }
            instead = Some(why);
            continue;
        }
        let mut opts = options();
        configure(&mut opts, attempt);
        tracing::info!("drawing with {}", attempt.name());
        gl_tried |= attempt == Attempt::OpenGl;
        let make = creator.clone();
        let gl_checked = plan.gl_checked;
        // Why this way: the plan's reason for its first, the last one's failure for another.
        let why_not = match &instead {
            Some(w) => w.clone(),
            None => plan.because.words(GPU.map_or("", |g| g.name())),
        };
        result = eframe::run_native(
            name,
            opts,
            Box::new(move |cc| {
                let make = make.borrow_mut().take().ok_or("the app was already made")?;
                DREW.store(true, Ordering::Relaxed);
                started(cc, attempt, why_not, gl_checked);
                pacing_known(cc);
                // Making the app is MDM's own work, not the API's: off the first frame's clock.
                own_work_begin();
                let app = make(cc);
                own_work_end();
                Ok(Box::new(app))
            }),
        );
        // A failure after the app was made is the app's own (or a later one): no retry.
        let Err(e) = &result else { break };
        if creator.borrow().is_none() {
            break;
        }
        let why = format!("{} didn't start: {e}", attempt.name());
        tracing::warn!("{why}");
        let reason = why_failed(e);
        // Just after a lost card (#1974): the driver resetting, not this way failing here.
        let passing = after_loss(reason, unix_now(), &losses());
        if passing && watched.is_some() {
            tracing::warn!(
                "{} didn't start just after the graphics card was lost (its driver may still be resetting): not remembered, tried again at the next start",
                attempt.name()
            );
        }
        if matches!(attempt, Attempt::Gpu(_)) && !passing {
            set_failed(None, reason, None);
        }
        if let Some(way) = watched {
            if !passing {
                remember_failure(way, reason, &format!("{e}"));
            }
            if let Some((starting, _)) = way.files() {
                let _ = std::fs::remove_file(starting);
            }
        }
        instead = Some(why);
    }
    result
}

/// Mesa's llvmpipe loaded (#476): Windows only, where [`plan`] asks for it.
fn load_llvmpipe() -> Result<(), String> {
    let dll = mesa_dll().ok_or("Mesa's llvmpipe isn't in the data folder")?;
    #[cfg(windows)]
    {
        crate::win32::load_mesa(&dll)?;
        tracing::info!("Mesa's OpenGL loaded from {}", dll.display());
        Ok(())
    }
    // LLVMPIPE_HERE is Windows' only: mesa_dll() is None elsewhere.
    #[cfg(not(windows))]
    {
        let _ = dll;
        Err("Mesa's llvmpipe is Windows' only".into())
    }
}

/// The window's options for one way of drawing.
fn configure(opts: &mut eframe::NativeOptions, attempt: Attempt) {
    // No dithering (eframe's default adds a fraction of a level of noise to every colour before
    // rounding it to 8 bits): each renderer rounds that noise with its own precision, so a flat
    // colour came out a level apart, pixel by pixel, from one renderer to the next (the title
    // bar's #2672ec as 37/38 and 113/114). Without it a colour MDM composed whole
    // (`crate::pixels`) is drawn as it is by every renderer.
    opts.dithering = false;
    match attempt {
        // Mesa's OpenGL is loaded already (`run`); the test copies' OpenGL that fails is Windows'
        // own, not this one.
        Attempt::Llvmpipe => opts.renderer = eframe::Renderer::Glow,
        Attempt::OpenGl => {
            opts.renderer = eframe::Renderer::Glow;
            // MDM_TEST_NO_OPENGL=1 (off-screen test copies): a pixel format no OpenGL has, as on
            // a computer whose only OpenGL is Windows' own 1.1 (Remote Desktop, a VM). A power of
            // two of samples: glutin asserts it in debug builds (255 panicked there).
            if testing("MDM_TEST_NO_OPENGL") {
                opts.multisampling = 128;
                opts.depth_buffer = 255;
                opts.stencil_buffer = 255;
            }
        }
        #[cfg(gpu)]
        Attempt::Gpu(adapters) => {
            opts.renderer = eframe::Renderer::Wgpu;
            opts.wgpu_options = gpu::options(adapters);
        }
        // Not built here (plan() never asks for it).
        #[cfg(not(gpu))]
        Attempt::Gpu(_) => opts.renderer = eframe::Renderer::Glow,
    }
    PACED.store(false, Ordering::Relaxed);
    let swaps = swaps();
    let gl = matches!(attempt, Attempt::OpenGl | Attempt::Llvmpipe);
    let hooked = gl && swaps != Swaps::Own;
    GL_HOOKED.store(hooked, Ordering::Relaxed);
    // Every OpenGL start: its paints that fail are watched (#1448); with Swaps::Own, the swaps
    // are eframe's own (swap_waits gives back what eframe gives).
    if gl {
        opts.viewport_hooks = Some(std::sync::Arc::new(GlHooks(swaps)));
    }
}

/// The app is being made: what draws is known.
/// `why`: why this way (the plan's reason, or why the way before it didn't start).
/// `gl_checked`: the plan's (an OpenGL that can't draw MDM starts MDM again without it).
fn started(cc: &eframe::CreationContext<'_>, attempt: Attempt, why: String, gl_checked: bool) {
    #[cfg(gpu)]
    let gpu = cc.wgpu_render_state.as_ref().map(|rs| {
        let info = rs.adapter.get_info();
        let driver = [&info.driver, &info.driver_info]
            .into_iter()
            .filter(|d| !d.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        mark_adapter(&info.name, Some(driver.as_str()).filter(|d| !d.is_empty()));
        gpu::describe(&info)
    });
    #[cfg(not(gpu))]
    let gpu: Option<String> = None;
    // OpenGL names its card and driver too (#280: a freeze inside Intel's OpenGL driver came
    // with "OpenGL" alone).
    #[cfg(unix)]
    use crate::unix::gl_driver;
    #[cfg(windows)]
    use crate::win32::gl_driver;
    let detail = gpu
        .or_else(|| {
            cc.gl.as_ref().map(|gl| {
                // "NVIDIA GeForce RTX 4060 Laptop GPU/PCIe/SSE2 (3.3.0 NVIDIA 621.24)": its
                // GL_RENDERER and its GL_VERSION.
                let driver = gl_driver(gl);
                match driver.strip_suffix(')').and_then(|d| d.rsplit_once(" (")) {
                    Some((renderer, version)) => mark_adapter(renderer, Some(version)),
                    None => mark_adapter(&driver, None),
                }
                format!("{} on {driver}", attempt.name())
            })
        })
        .unwrap_or_else(|| attempt.name().to_owned());
    tracing::info!(
        "drawing with {detail}, {} ms after start ({why})",
        since_start()
    );
    // An OpenGL that can't draw MDM: MDM starts again without it (#835).
    if let Some(gl) = &cc.gl {
        check_gl(gl, gl_checked, &gl_driver(gl));
    }
    // A software renderer (WARP, lavapipe), chosen or the only adapter: View → Draw with says so.
    #[cfg(gpu)]
    if let Some(rs) = &cc.wgpu_render_state {
        let cpu = rs.adapter.get_info().device_type == eframe::wgpu::DeviceType::Cpu;
        SOFTWARE.store(cpu, Ordering::Relaxed);
    }
    LLVMPIPE.store(attempt == Attempt::Llvmpipe, Ordering::Relaxed);
    // The crash reports say it, and why ("OpenGL on Intel(R) UHD Graphics 620 (4.6.0 - Build …)
    // — Direct3D 12 failed here before: …").
    crate::crash::renderer(&format!("{detail} — {why}"));
    // Errors are logged, not panics, and a lost graphics card starts MDM again.
    #[cfg(gpu)]
    if let Some(rs) = &cc.wgpu_render_state {
        gpu::watch_device(&rs.device);
        gpu::keep_queue(&rs.queue);
    }
    let _ = ACTIVE.set(attempt.api());
}

/// `/show renderer-lost` (off-screen test copies): the system's API's device lost on purpose
/// (MDM starts again).
#[cfg(gpu)]
pub fn test_device_lost() {
    gpu::lose_device();
}

/// `/show gpu-busy:<ms>` (off-screen test copies): about `ms` of work queued on the graphics
/// card (or its software renderer, `MDM_RENDERER=warp`), as a card held up by its driver or by
/// another program keeps MDM's work waiting (#3345). On a thread of its own; it logs `gpu busy:`
/// once the work is queued.
#[cfg(gpu)]
pub fn test_gpu_busy(ms: u64) {
    gpu::busy_for_test(ms);
}

/// Is a panic (`message` at `location`) wgpu's own on a lost device? wgpu-core unwraps some of
/// the driver's results rather than tell the device-lost callback ([`gpu::watch_device`]):
/// #2128's Radeon lost its Direct3D 12 device (`CreateCommandList` failed with
/// DXGI_ERROR_DEVICE_REMOVED) as egui uploaded a texture, and `PendingWrites::activate`
/// panicked with "called `Result::unwrap()` on an `Err` value: Lost" at
/// `wgpu-core-30.0.1\src\device\queue.rs`. Only from wgpu's own code; `testing`
/// (`/show crash-test:wgpu-lost`): MDM's own test panic with that message counts too.
// No wgpu to lose a device in a build without it (Windows 7's).
#[cfg_attr(not(gpu), allow(dead_code))]
pub fn wgpu_lost_panic(message: &str, location: &str, testing: bool) -> bool {
    // `DeviceError::Lost` debug-printed by an `unwrap`, or shown ("Parent device is lost",
    // wgpu-hal's "Device is lost") by an `expect` or a panic of its own.
    let lost = message.ends_with("`Err` value: Lost")
        || message.to_ascii_lowercase().contains("device is lost");
    let in_wgpu = location
        .split(['/', '\\'])
        .any(|part| part.starts_with("wgpu-core") || part.starts_with("wgpu-hal"));
    lost && (in_wgpu || testing)
}

/// A panic is wgpu's own on a lost device ([`wgpu_lost_panic`]), in a session drawn with the
/// system's API: handled as the device-lost callback handles a loss (noted; the second within 10
/// minutes remembered as the card failing, so the next start draws with OpenGL), and MDM starts
/// again instead of a crash report: this copy ends here. Otherwise it returns, and the panic is
/// reported as any other.
pub fn lost_panic(message: &str, location: &str) {
    #[cfg(gpu)]
    {
        let testing = crate::offscreen() && crate::crash::testing();
        let drew_gpu = ACTIVE.get().is_some_and(|&a| Some(a) == GPU);
        if drew_gpu && wgpu_lost_panic(message, location, testing) {
            gpu::lost(&format!(
                "the graphics card was lost: wgpu panicked ({message} at {location})"
            ));
        }
    }
    let _ = (message, location);
}

/// eframe's wgpu set up for the system's API only: Direct3D 12, Vulkan or Metal.
#[cfg(gpu)]
mod gpu {
    use super::{
        Adapters, DRAWN, FIRST_FRAME_WITHIN, Failure, FirstFrameWatch, GPU, GPU_LOST, Way, Why,
        busy_between, clock_counted, file, processor_times, remember, remember_failure,
        start_again, testing,
    };
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
    use eframe::wgpu;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::time::{Duration, SystemTime};

    /// The API's name in the log and the crash reports.
    fn api() -> &'static str {
        GPU.map_or("wgpu", |g| g.name())
    }

    /// The number of the try under way (a failed one goes on to the next way in the same
    /// process): a try's watch ends when the next begins.
    static TRY: AtomicUsize = AtomicUsize::new(0);

    /// A try begins: its number.
    pub fn next_try() -> usize {
        TRY.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// The first frame of this try (`way`) must come within [`FIRST_FRAME_WITHIN`]; if it doesn't
    /// (a driver stuck in its first present, a window left black), that way is remembered as
    /// failed and MDM starts again, drawing the next way. Time with the processors saturated
    /// counts less ([`FirstFrameWatch`]): a busy computer is slow, not failing.
    pub fn watch_first_frame(way: Way, this_try: usize) {
        let _ = std::thread::Builder::new()
            .name("first frame watch".into())
            .spawn(move || {
                let done =
                    || DRAWN.load(Ordering::Relaxed) || TRY.load(Ordering::Relaxed) != this_try;
                let mut watch = FirstFrameWatch::default();
                let mut times = processor_times();
                while !watch.late() {
                    // Long enough for the processors' counters to tell how busy they were.
                    std::thread::sleep(Duration::from_millis(250));
                    if done() {
                        return;
                    }
                    let now = processor_times();
                    let busy = times.zip(now).and_then(|(a, b)| busy_between(a, b));
                    times = now;
                    // The API's time only: MDM's own work meanwhile isn't counted (#280).
                    if let Some(counted) = clock_counted() {
                        watch.look(counted, busy);
                    }
                }
                if done() {
                    return;
                }
                let busy = watch.busy();
                let saturated = if busy {
                    format!(
                        "; the processors saturated for {} s of the API's {} s, counted a sixth",
                        watch.saturated.as_secs(),
                        watch.counted.as_secs()
                    )
                } else {
                    String::new()
                };
                let why = format!(
                    "{} drew no first frame within {} s ({} s after start{saturated})",
                    way.name(),
                    FIRST_FRAME_WITHIN.as_secs(),
                    super::since_start() / 1000
                );
                let mut f = Failure::new(Why::NoFirstFrame, &why);
                f.busy = busy;
                remember(way, f);
                // Remembered as this reason, not as a start that ended before its first frame.
                if let Some((starting, _)) = way.files() {
                    let _ = std::fs::remove_file(starting);
                }
                start_again(&why);
            });
    }

    /// wgpu's errors go to the log instead of ending MDM (its default handler panics), and a
    /// device lost while MDM runs (a driver update or reset: none of the three APIs recovers
    /// by itself) starts MDM again, with the same API, or the next way after a second loss
    /// within 10 minutes.
    pub fn watch_device(device: &wgpu::Device) {
        device.on_uncaptured_error(Arc::new(|e| {
            tracing::error!("{}: {e}", api());
        }));
        device.set_device_lost_callback(|reason, message| {
            let testing = TEST_LOSS.load(Ordering::Relaxed);
            if reason != wgpu::DeviceLostReason::Unknown && !testing {
                return;
            }
            lost(&format!(
                "the graphics card was lost ({reason:?}: {message})"
            ));
        });
        let _ = DEVICE.set(device.clone());
    }

    /// The device is lost (`why`, for the log): noted, or, the second time within 10 minutes,
    /// remembered as the card (or its software renderer) failing here; then MDM starts again
    /// (this copy ends), drawing as the markers now say.
    pub fn lost(why: &str) {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let last = super::losses()[0];
        if super::lost_again(last, now) {
            // The card's, or its software renderer's when that is what drew.
            let way = if super::software() {
                Way::Software
            } else {
                Way::Card
            };
            let details = format!("{why}, twice within 10 minutes");
            remember_failure(way, Why::LostTwice, &details);
        } else if let Some(f) = file(GPU_LOST) {
            let _ = std::fs::write(f, now.to_string());
        }
        start_again(why);
    }

    static DEVICE: std::sync::OnceLock<wgpu::Device> = std::sync::OnceLock::new();

    /// Each main-window pass, before its frame is painted: wgpu notices a lost device here and
    /// calls [`watch_device`]'s callback, before painting with it would fail.
    pub fn poll() {
        if let Some(d) = DEVICE.get() {
            let _ = d.poll(wgpu::PollType::Poll);
        }
    }
    static QUEUE: std::sync::OnceLock<wgpu::Queue> = std::sync::OnceLock::new();

    /// The queue MDM draws with, for [`busy_for_test`].
    pub fn keep_queue(queue: &wgpu::Queue) {
        let _ = QUEUE.set(queue.clone());
    }

    /// `/show gpu-busy:<ms>` ([`super::test_gpu_busy`]): about `ms` of a compute shader's work
    /// queued, in batches of about 100 ms each (a card's driver resets one that runs for
    /// seconds). The batch is timed first, then the rest is queued without waiting.
    pub fn busy_for_test(ms: u64) {
        let (Some(device), Some(queue)) = (DEVICE.get().cloned(), QUEUE.get().cloned()) else {
            tracing::warn!("gpu busy: no graphics device (OpenGL or none draws)");
            return;
        };
        let _ = std::thread::Builder::new()
            .name("gpu busy (test)".into())
            .spawn(move || {
                const SHADER: &str = "
                    struct Params { iters: u32 }
                    @group(0) @binding(0) var<storage, read_write> out: array<u32>;
                    @group(0) @binding(1) var<uniform> params: Params;
                    @compute @workgroup_size(64)
                    fn main(@builtin(global_invocation_id) id: vec3<u32>) {
                        var x: u32 = id.x;
                        for (var i: u32 = 0u; i < params.iters; i = i + 1u) {
                            // A read that depends on the last: no compiler shortens the loop.
                            x = x * 1664525u + 1013904223u + out[(x ^ i) & 4095u];
                        }
                        out[id.x] = x;
                    }";
                const GROUPS: u32 = 64;
                let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("gpu busy (test)"),
                    source: wgpu::ShaderSource::Wgsl(SHADER.into()),
                });
                let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("gpu busy (test)"),
                    layout: None,
                    module: &module,
                    entry_point: Some("main"),
                    compilation_options: Default::default(),
                    cache: None,
                });
                let out = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("gpu busy (test) out"),
                    size: u64::from(GROUPS * 64 * 4),
                    usage: wgpu::BufferUsages::STORAGE,
                    mapped_at_creation: false,
                });
                let params = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("gpu busy (test) params"),
                    size: 16,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("gpu busy (test)"),
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: out.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: params.as_entire_binding(),
                        },
                    ],
                });
                let batch = |iters: u32| {
                    let mut p = [0u8; 16];
                    p[..4].copy_from_slice(&iters.to_le_bytes());
                    queue.write_buffer(&params, 0, &p);
                    let mut enc = device.create_command_encoder(&Default::default());
                    {
                        let mut pass = enc.begin_compute_pass(&Default::default());
                        pass.set_pipeline(&pipeline);
                        pass.set_bind_group(0, &group, &[]);
                        pass.dispatch_workgroups(GROUPS, 1, 1);
                    }
                    queue.submit([enc.finish()]);
                };
                let timed = |iters: u32| {
                    let began = std::time::Instant::now();
                    batch(iters);
                    let _ = device.poll(wgpu::PollType::wait_indefinitely());
                    began.elapsed()
                };
                // One batch first, not counted: its first run includes making the pipeline.
                timed(1);
                // What a batch costs besides its loop (submitting it, waiting for it).
                let base = timed(1);
                // The loop made longer until it takes most of a batch's time.
                let mut iters: u32 = 1 << 10;
                let per = loop {
                    let took = timed(iters);
                    if (took >= base * 4 && took >= Duration::from_millis(30)) || iters >= 1 << 28 {
                        break took;
                    }
                    iters = iters.saturating_mul(4);
                };
                // Batches of about 100 ms of the loop's work each, as many as `ms` takes.
                let loop_s = (per.saturating_sub(base)).as_secs_f64().max(1e-6);
                let scaled =
                    (f64::from(iters) * 0.1 / loop_s).clamp(1.0, f64::from(u32::MAX)) as u32;
                let n = ms.div_ceil(100).max(1);
                let queued = std::time::Instant::now();
                for _ in 0..n {
                    batch(scaled);
                }
                tracing::info!(
                    "gpu busy: {n} batches of about 100 ms queued ({} ms measured at {iters} \
                     iterations, {} ms of it besides the loop; {scaled} iterations each)",
                    per.as_millis(),
                    base.as_millis()
                );
                // Asked again and again, never waited for: wgpu holds a lock through such a wait
                // (`Device::poll`, its snatch lock) that the main window's present needs too, so
                // this thread, not the busy card, would stop the window until the work was done.
                let (done, finished) = std::sync::mpsc::channel();
                queue.on_submitted_work_done(move || {
                    let _ = done.send(());
                });
                while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                    finished.recv_timeout(Duration::from_millis(50))
                {
                    let _ = device.poll(wgpu::PollType::Poll);
                }
                tracing::info!(
                    "gpu busy: the work was done {} ms after it was queued",
                    queued.elapsed().as_millis()
                );
            });
    }

    /// A new window is waiting for the card ([`earlier_work_busy`]).
    static WAITING: AtomicBool = AtomicBool::new(false);
    /// The wait under way's number, and the last one whose work the card finished.
    static ASKED: AtomicU64 = AtomicU64::new(0);
    static DONE: AtomicU64 = AtomicU64::new(0);

    /// Whether the graphics card still has work of MDM's to finish that was sent to it before a
    /// new window first waited (#3345: wgpu makes a new window's surface only once the card has
    /// finished all of it, and waits for that without a limit). Asked without waiting: the
    /// card's own word that the work is done comes through wgpu's poll. Only that earlier work
    /// counts: the frames drawn while the window waits are a healthy card's few milliseconds,
    /// and with them counted the queue is never found empty while windows are drawn.
    pub fn earlier_work_busy() -> bool {
        let (Some(device), Some(queue)) = (DEVICE.get(), QUEUE.get()) else {
            return false;
        };
        // Nothing in flight at all (the usual case): no wait.
        if device
            .poll(wgpu::PollType::Poll)
            .is_ok_and(|status| status.is_queue_empty())
        {
            WAITING.store(false, Ordering::Relaxed);
            return false;
        }
        if !WAITING.swap(true, Ordering::Relaxed) {
            let asked = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
            queue.on_submitted_work_done(move || DONE.store(asked, Ordering::Relaxed));
            return true;
        }
        let done = DONE.load(Ordering::Relaxed) >= ASKED.load(Ordering::Relaxed);
        if done {
            WAITING.store(false, Ordering::Relaxed);
        }
        !done
    }

    /// The new window opened (or stopped waiting): the next one waits for the work sent then.
    pub fn end_wait() {
        WAITING.store(false, Ordering::Relaxed);
    }

    static TEST_LOSS: AtomicBool = AtomicBool::new(false);

    /// `/show renderer-lost` (off-screen test copies): lose the device on purpose.
    pub fn lose_device() {
        if let Some(d) = DEVICE.get() {
            TEST_LOSS.store(true, Ordering::Relaxed);
            d.destroy();
            poll();
        }
    }

    /// [`super::probe`]: the instance, adapter and device a start with `Adapters::Any` would
    /// make, without a surface (an adapter fits any window then), dropped at once.
    #[cfg(windows)]
    pub fn probe() -> Result<String, String> {
        let config = options(Adapters::Any);
        let WgpuSetup::CreateNew(setup) = &config.wgpu_setup else {
            return Err("no instance to create".into());
        };
        let Some(select) = setup.native_adapter_selector.as_ref() else {
            return Err("no adapter selector".into());
        };
        // wgpu's futures are ready at once on native systems: a plain runtime runs them.
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .map_err(|e| format!("no runtime: {e}"))?;
        rt.block_on(async {
            let instance = config.wgpu_setup.new_instance().await;
            let list = instance
                .enumerate_adapters(setup.instance_descriptor.backends)
                .await;
            let adapter = select(&list, None)?;
            let info = adapter.get_info();
            adapter
                .request_device(&(setup.device_descriptor)(&adapter))
                .await
                .map_err(|e| format!("{} can't start: {e}", describe(&info)))?;
            Ok(describe(&info))
        })
    }

    pub fn options(adapters: Adapters) -> WgpuConfiguration {
        let mut setup = WgpuSetupCreateNew::without_display_handle();
        let desc = &mut setup.instance_descriptor;
        // The system's API only, and nothing from WGPU_* variables: what draws is MDM's choice.
        desc.flags = wgpu::InstanceFlags::from_build_config();
        #[cfg(windows)]
        {
            desc.backends = wgpu::Backends::DX12;
            desc.backend_options = wgpu::BackendOptions {
                dx12: wgpu::Dx12BackendOptions {
                    // Windows' own compiler (d3dcompiler_47.dll): no dxcompiler.dll looked for
                    // on the PATH, where any program could have put one.
                    shader_compiler: wgpu::Dx12Compiler::Fxc,
                    ..Default::default()
                },
                ..Default::default()
            };
        }
        // Vulkan's loader still reads its own variables (VK_ICD_FILENAMES, VK_LOADER_*): the
        // system's way to pick a driver, and the lab's to take it away (#206).
        #[cfg(target_os = "linux")]
        {
            desc.backends = wgpu::Backends::VULKAN;
        }
        #[cfg(target_os = "macos")]
        {
            desc.backends = wgpu::Backends::METAL;
        }
        setup.power_preference = wgpu::PowerPreference::LowPower;
        setup.native_adapter_selector = Some(Arc::new(move |list, surface| {
            let kinds: Vec<(wgpu::DeviceType, bool)> = list
                .iter()
                .map(|a| {
                    let fits = surface.is_none_or(|s| a.is_surface_supported(s));
                    (a.get_info().device_type, fits)
                })
                .collect();
            match super::choose(&kinds, adapters, cfg!(target_os = "macos")) {
                Some(i) => Ok(list[i].clone()),
                None => Err(format!(
                    "no {} {} adapter among [{}]",
                    match adapters {
                        Adapters::Hardware => "hardware",
                        Adapters::Software => "software",
                        Adapters::Any => "usable",
                        Adapters::Nothing => "(none wanted)",
                    },
                    api(),
                    list.iter()
                        .map(|a| describe(&a.get_info()))
                        .collect::<Vec<_>>()
                        .join("; ")
                )),
            }
        }));
        setup.device_descriptor = Arc::new(|_adapter| wgpu::DeviceDescriptor {
            label: Some("MDM"),
            required_limits: wgpu::Limits {
                // As eframe asks: windows as large as 4K and more.
                max_texture_dimension_2d: 8192,
                // Direct3D 12 keeps one descriptor heap this large, in the graphics card's memory
                // and a copy in MDM's: wgpu's default (a million, 32 MB each) is for games. egui
                // uses one per texture (icons, fonts, file icons): a few hundred. (Vulkan and
                // Metal size their pools by use; the cap costs them nothing.)
                max_non_sampler_bindings: 65_536,
                ..wgpu::Limits::default()
            },
            // Small memory blocks: a download manager's windows need little, and it often sits
            // in the tray.
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        });
        // A software renderer as a card (MDM_TEST_SOFTWARE_CARD=1) is said in the log.
        if testing("MDM_TEST_SOFTWARE_CARD") {
            tracing::info!("testing: a software renderer counts as a graphics card");
        }
        WgpuConfiguration {
            wgpu_setup: WgpuSetup::CreateNew(setup),
            ..Default::default()
        }
    }

    /// The adapter's vendor and driver as words ("NVIDIA", "radv", "Intel open-source Mesa
    /// driver"), for the log ([`super::pacing_known`]): NVIDIA's PCI vendor id said by name too.
    pub fn vendor_name(info: &wgpu::AdapterInfo) -> String {
        const NVIDIA: u32 = 0x10de;
        let said = format!("{} {}", info.driver, info.driver_info);
        if info.vendor == NVIDIA && !said.to_ascii_lowercase().contains("nvidia") {
            format!("NVIDIA {said}")
        } else {
            said
        }
    }

    pub fn describe(info: &wgpu::AdapterInfo) -> String {
        let mut s = format!("{} on {}", api(), info.name);
        let driver = [&info.driver, &info.driver_info]
            .into_iter()
            .filter(|d| !d.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        if !driver.is_empty() {
            s.push_str(&format!(" (driver {driver})"));
        }
        if info.device_type == wgpu::DeviceType::Cpu {
            s.push_str(" [software]");
        }
        s
    }
}

/// The adapter to draw with, among (kind, can draw to the window) in the system's order (the
/// one showing the main screen first on Windows; Mesa's device-select layer puts the default
/// one, or `DRI_PRIME`'s, first on Linux): the first fitting one of the kinds `adapters`
/// allows. `integrated_first` (macOS, whose order puts no card first): of the cards, a built-in
/// one before a separate one, as macOS itself picks for a program that asks for little, so a
/// Mac's separate card can sleep.
#[cfg(gpu)]
fn choose(
    list: &[(eframe::wgpu::DeviceType, bool)],
    adapters: Adapters,
    integrated_first: bool,
) -> Option<usize> {
    use eframe::wgpu::DeviceType;
    // MDM_TEST_NO_HARDWARE=1 (off-screen test copies): no graphics card's driver, only a
    // software renderer, as over Remote Desktop. MDM_TEST_SOFTWARE_CARD=1: the other way, a
    // software renderer taken for a card (lavapipe in the lab's virtual machines, which have no
    // graphics card, to check what a card's start does). MDM_TEST_NO_SOFTWARE=1: no software
    // renderer either (WARP failing, #847: the way on to OpenGL). `after-loss`: no card just
    // after a lost one ([`reset_testing`], #1974).
    let no_card = testing("MDM_TEST_NO_HARDWARE") || reset_testing();
    let soft_card = testing("MDM_TEST_SOFTWARE_CARD");
    let no_soft = testing("MDM_TEST_NO_SOFTWARE");
    let hardware = |t: DeviceType| (t != DeviceType::Cpu || soft_card) && !no_card;
    let integrated = |t: DeviceType| t == DeviceType::IntegratedGpu && !no_card;
    let software = |t: DeviceType| t == DeviceType::Cpu && !no_soft;
    let first =
        |want: &dyn Fn(DeviceType) -> bool| list.iter().position(|&(t, fits)| fits && want(t));
    let card = || {
        integrated_first
            .then(|| first(&integrated))
            .flatten()
            .or_else(|| first(&hardware))
    };
    match adapters {
        Adapters::Hardware => card(),
        Adapters::Software => first(&software),
        Adapters::Any => card().or_else(|| first(&software)),
        Adapters::Nothing => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// #3345: a new window waits while the graphics card is busy, at most `NEW_WINDOW_WAIT`
    /// counted from the first pass it waited in; never while the card has nothing to do.
    #[test]
    fn a_new_window_waits_for_a_busy_card_for_a_while_only() {
        assert!(may_open(false, None), "an idle card: at once");
        assert!(
            may_open(false, Some(Duration::from_secs(3))),
            "the card done: at once"
        );
        assert!(!may_open(true, None), "a busy card: the window waits");
        assert!(!may_open(
            true,
            Some(NEW_WINDOW_WAIT - Duration::from_millis(1))
        ));
        assert!(
            may_open(true, Some(NEW_WINDOW_WAIT)),
            "then it opens all the same"
        );
    }

    /// X11: only the main window waits for the refresh, and only while it's shown; XWayland:
    /// none (#347, #1025); elsewhere every window keeps what eframe gave it.
    #[test]
    fn one_window_at_most_waits_for_the_refresh() {
        for (main, shown, waits) in [
            (true, true, true),
            (true, false, false),
            (false, true, false),
            (false, false, false),
        ] {
            assert_eq!(swap_waits(Swaps::MainOnly, main, shown, true), waits);
            assert!(!swap_waits(Swaps::MainOnly, main, shown, false));
            assert!(!swap_waits(Swaps::NoneWait, main, shown, true));
            assert!(swap_waits(Swaps::Own, main, shown, true));
            assert!(!swap_waits(Swaps::Own, main, shown, false));
        }
    }

    /// A window is shown unless the system says it's minimized or covered.
    #[test]
    fn a_window_is_shown_unless_minimized_or_covered() {
        let info = |minimized, occluded| egui::ViewportInfo {
            minimized,
            occluded,
            ..Default::default()
        };
        assert!(shown(&info(None, None)));
        assert!(shown(&info(Some(false), None)));
        assert!(shown(&info(Some(false), Some(false))));
        assert!(!shown(&info(Some(true), None)));
        assert!(!shown(&info(None, Some(true))));
        assert!(!shown(&info(Some(false), Some(true))));
    }

    /// The hooks eframe asks: the main window is the root viewport.
    #[test]
    fn the_hooks_ask_for_the_main_window_by_its_viewport() {
        use eframe::ViewportHooks as _;
        let hooks = GlHooks(Swaps::MainOnly);
        let info = egui::ViewportInfo::default();
        assert!(hooks.swap_waits_for_vsync(egui::ViewportId::ROOT, &info, true));
        let dialog = egui::ViewportId::from_hash_of("dialog");
        assert!(!hooks.swap_waits_for_vsync(dialog, &info, true));
        let minimized = egui::ViewportInfo {
            minimized: Some(true),
            ..Default::default()
        };
        assert!(!hooks.swap_waits_for_vsync(egui::ViewportId::ROOT, &minimized, true));
    }

    /// Every OpenGL start has the hooks (the paints that fail are watched, #1448), and they
    /// leave the swaps as eframe gives them where the system's own choice is kept.
    #[test]
    fn every_opengl_start_has_the_hooks() {
        use eframe::ViewportHooks as _;
        let mut opts = eframe::NativeOptions::default();
        configure(&mut opts, Attempt::OpenGl);
        assert!(opts.viewport_hooks.is_some());
        let hooks = GlHooks(Swaps::Own);
        let info = egui::ViewportInfo::default();
        let dialog = egui::ViewportId::from_hash_of("dialog");
        for vsync in [true, false] {
            assert_eq!(hooks.swap_waits_for_vsync(dialog, &info, vsync), vsync);
        }
        // A failure eframe tells of, short of a lost device, is only logged (no start again:
        // this test would end).
        hooks.gl_paint_failed(egui::ViewportId::ROOT, "test", 1, Duration::ZERO);
        hooks.gl_paint_failed(dialog, "test", 9, Duration::from_secs(60));
        #[cfg(gpu)]
        {
            let mut opts = eframe::NativeOptions::default();
            configure(&mut opts, Attempt::Gpu(Adapters::Hardware));
            assert!(opts.viewport_hooks.is_none());
        }
    }

    /// A paint that fails now and then is passing; one that keeps failing is OpenGL lost, the
    /// main window's sooner than a dialog's (#1448: Intel's wglMakeCurrent as a dialog closed).
    #[test]
    fn opengl_is_lost_when_its_paints_keep_failing() {
        let s = Duration::from_secs;
        // Once, or a few times quickly (a dialog closing): passing.
        assert!(!gl_lost(true, 1, Duration::ZERO));
        assert!(!gl_lost(false, 3, Duration::from_millis(300)));
        // Many times, but not for long: passing still.
        assert!(!gl_lost(true, 20, Duration::from_millis(1900)));
        // For long, but only a few paints (the window is painted rarely): not yet.
        assert!(!gl_lost(true, 4, s(60)));
        // The main window: 5 paints over 2 s; another: 10 over 5 s.
        assert!(gl_lost(true, 5, s(2)));
        assert!(!gl_lost(false, 5, s(2)));
        assert!(!gl_lost(false, 10, s(4)));
        assert!(gl_lost(false, 10, s(5)));
    }

    /// A device lost twice within 10 minutes (Direct3D's, or OpenGL's context): its way fails.
    #[test]
    fn a_second_loss_within_ten_minutes_counts() {
        let now = 1_800_000_000;
        assert!(!lost_again(None, now));
        assert!(lost_again(Some(now - 60), now));
        assert!(lost_again(Some(now - 599), now));
        assert!(!lost_again(Some(now - 600), now));
        assert!(!lost_again(Some(now - 86_400), now));
        // A clock set back since: as just now.
        assert!(lost_again(Some(now + 30), now));
    }

    /// #2128: wgpu's own panic on a lost Direct3D 12 device is a lost card; a panic elsewhere,
    /// or another of wgpu's, isn't.
    #[test]
    fn wgpus_panic_on_a_lost_device_is_a_lost_card() {
        let unwrapped = "called `Result::unwrap()` on an `Err` value: Lost";
        // As #2128's report has it (Windows), and as a Linux or macOS build's path would.
        let windows = r"cargo\registry\src\index.crates.io-1949cf8c6b5b557f\wgpu-core-30.0.1\src\device\queue.rs:503:22";
        let unix = "/home/me/.cargo/registry/src/index.crates.io-x/wgpu-hal-30.0.1/src/vulkan/device.rs:10:5";
        assert!(wgpu_lost_panic(unwrapped, windows, false));
        assert!(wgpu_lost_panic(unwrapped, unix, false));
        assert!(wgpu_lost_panic("Parent device is lost", windows, false));
        assert!(wgpu_lost_panic("Validation: Device is lost", unix, false));
        // Another of wgpu's panics: a crash as any other.
        let oom = "called `Result::unwrap()` on an `Err` value: OutOfMemory";
        assert!(!wgpu_lost_panic(oom, windows, false));
        // The same words from MDM's or egui's code: not wgpu's loss (unless testing).
        let own = r"crates\app\src\crash.rs:900:21";
        assert!(!wgpu_lost_panic(unwrapped, own, false));
        assert!(!wgpu_lost_panic(
            unwrapped,
            "crates/egui-wgpu/src/winit.rs:914:9",
            false
        ));
        assert!(wgpu_lost_panic(unwrapped, own, true));
        assert!(!wgpu_lost_panic(
            "crash test: a panic on purpose",
            own,
            true
        ));
        // A crate merely named like wgpu's isn't it.
        assert!(!wgpu_lost_panic(
            unwrapped,
            "src/my-wgpu-core/lib.rs:1:1",
            false
        ));
    }

    #[test]
    fn the_setting_or_an_override_then_the_other_way() {
        let gpu = Attempt::Gpu(Adapters::Hardware);
        let any = Attempt::Gpu(Adapters::Any);
        let soft = Attempt::Gpu(Adapters::Software);
        let Some(api) = GPU else {
            // No wgpu here: OpenGL whatever was asked; watched in Windows 7's build, where its
            // failure brings Mesa's llvmpipe (#2651).
            for p in [
                plan(None, None, NONE),
                plan(Some(Api::Vulkan), None, NONE),
                plan(None, Some("gpu"), NONE),
            ] {
                assert_eq!(p.attempts, [Attempt::OpenGl]);
                assert_eq!(p.watched(), GL_ONLY_WITH_LLVMPIPE);
            }
            return;
        };
        // The system's API chosen: it, watched; OpenGL behind it, then a software renderer.
        let p = plan(Some(api), None, NONE);
        assert_eq!(p.attempts, [gpu, Attempt::OpenGl, soft]);
        assert!(p.watched());
        // ... unless it failed here before: OpenGL, watched on Windows (#847: its failure sends
        // the next start to the software renderer).
        let p = plan(Some(api), None, k(true, false, false));
        assert_eq!(p.attempts, [Attempt::OpenGl, any]);
        assert_eq!(p.watched(), WATCH_GL);
        // Nothing chosen: Direct3D on Windows (#89), OpenGL on Linux, macOS (#206) and 32-bit
        // Windows.
        let p = plan(None, None, NONE);
        if DEFAULT == Api::Direct3D {
            assert_eq!(p.attempts, [gpu, Attempt::OpenGl, soft]);
            assert!(p.watched());
            assert_eq!(
                plan(None, None, k(true, false, false)).attempts,
                [Attempt::OpenGl, any]
            );
        } else {
            assert_eq!(p.attempts, [Attempt::OpenGl, any]);
            // Watched on Windows (32-bit), as OpenGL chosen is.
            assert_eq!(p.watched(), WATCH_GL);
        }
        // The card's start is watched, and OpenGL's where its failure would send the next start
        // to the software renderer (Windows).
        let p = plan(Some(api), None, NONE);
        let gl_watched = if WATCH_GL {
            vec![gpu, Attempt::OpenGl]
        } else {
            vec![gpu]
        };
        assert_eq!(p.watch, gl_watched);
        // OpenGL chosen: kept, the system's API only if OpenGL can't start.
        let p = plan(Some(Api::OpenGl), None, NONE);
        assert_eq!(p.attempts, [Attempt::OpenGl, any]);
        assert_eq!(p.watched(), WATCH_GL);
        // Another system's API chosen (a settings file from another computer): the default.
        for other in [Api::Direct3D, Api::Vulkan, Api::Metal]
            .into_iter()
            .filter(|&a| a != api)
        {
            assert_eq!(plan(Some(other), None, NONE), plan(None, None, NONE));
            assert_eq!(chosen(Some(other)), DEFAULT);
        }
        // Overrides win, failure or not, and aren't watched: by the API's own name or `gpu`.
        for name in [api.key(), "gpu", "GPU"] {
            let p = plan(Some(Api::OpenGl), Some(name), k(true, false, false));
            assert_eq!(p.attempts, [gpu, Attempt::OpenGl]);
            assert!(!p.watched());
        }
        let p = plan(Some(api), Some("gl"), NONE);
        assert_eq!(p.attempts, [Attempt::OpenGl, any]);
        let p = plan(None, Some("software"), NONE);
        assert_eq!(p.attempts, [soft, Attempt::OpenGl]);
        // An unknown name, or another system's API, is ignored.
        let default = plan(None, None, NONE).attempts[0];
        assert_eq!(plan(None, Some("glide"), NONE).attempts[0], default);
        for other in ["direct3d", "vulkan", "metal"]
            .into_iter()
            .filter(|&n| n != api.key())
        {
            assert_eq!(plan(None, Some(other), NONE).attempts[0], default);
        }
        // Each system's own names.
        let names: &[(&str, Attempt)] = match api {
            Api::Direct3D => &[("d3d", gpu), ("dx12", gpu), ("warp", soft)],
            Api::Vulkan => &[("vk", gpu), ("lavapipe", soft), ("vulkan-software", soft)],
            _ => &[("metal", gpu)],
        };
        for &(name, want) in names {
            assert_eq!(plan(None, Some(name), NONE).attempts[0], want, "{name}");
        }
    }

    /// Nothing remembered.
    const NONE: Known = Known {
        card_failed: false,
        software_failed: false,
        gl_failed: false,
        llvmpipe: false,
        llvmpipe_failed: false,
    };

    /// What the data folder remembers: the card failed, its software renderer failed, OpenGL
    /// can't draw MDM.
    fn k(card_failed: bool, software_failed: bool, gl_failed: bool) -> Known {
        Known {
            card_failed,
            software_failed,
            gl_failed,
            ..NONE
        }
    }

    /// Windows, a card without Direct3D 12 (#847): OpenGL, watched; once it failed there (no
    /// start, too old, no first frame, a freeze inside its driver), Direct3D 12 on WARP, watched;
    /// WARP failing too, OpenGL again, no longer watched.
    #[cfg(all(windows, gpu))]
    #[test]
    fn windows_draws_with_warp_once_opengl_failed() {
        let (d3d, warp, gl, any) = (
            Attempt::Gpu(Adapters::Hardware),
            Attempt::Gpu(Adapters::Software),
            Attempt::OpenGl,
            Attempt::Gpu(Adapters::Any),
        );
        // Nothing chosen means Direct3D where it is the default (not on 32-bit Windows).
        for setting in [Some(Api::Direct3D)]
            .into_iter()
            .chain((DEFAULT == Api::Direct3D).then_some(None))
        {
            // A card with Direct3D 12: as before; OpenGL's start after it is watched too.
            let p = plan(setting, None, NONE);
            assert_eq!(p.attempts, [d3d, gl, warp]);
            assert_eq!(p.watch, [d3d, gl]);
            // No Direct3D 12 on the card (also an older MDM's direct3d-failed.txt): OpenGL.
            let p = plan(setting, None, k(true, false, false));
            assert_eq!(p.attempts, [gl, any]);
            assert_eq!(p.watch, [gl]);
            assert_eq!(p.because, Because::FailedBefore);
            // ... and OpenGL failed there: WARP, watched, OpenGL only if it can't start.
            let p = plan(setting, None, k(true, false, true));
            assert_eq!(p.attempts, [warp, gl]);
            assert_eq!(p.watch, [warp]);
            assert_eq!(p.because, Because::OpenGlUnfit);
            // ... and WARP too: OpenGL, nothing else drew, watched no more.
            let p = plan(setting, None, k(true, true, true));
            assert_eq!(p.attempts, [gl, any]);
            assert!(!p.watched());
            // WARP failed, OpenGL not (yet): OpenGL, watched; its failure then changes nothing.
            let p = plan(setting, None, k(true, true, false));
            assert_eq!(p.attempts, [gl, any]);
            assert_eq!(p.watch, [gl]);
        }
        // OpenGL chosen: kept and watched; once it failed here, the card, else WARP.
        let p = plan(Some(Api::OpenGl), None, NONE);
        assert_eq!((p.attempts, p.watch), (vec![gl, any], vec![gl]));
        assert_eq!(p.because, Because::Chosen);
        let p = plan(Some(Api::OpenGl), None, k(false, false, true));
        assert_eq!(p.attempts, [any, gl]);
        assert_eq!(p.because, Because::OpenGlUnfit);
        let p = plan(Some(Api::OpenGl), None, k(true, false, true));
        assert_eq!((p.attempts, p.watch), (vec![warp, gl], vec![warp]));
        // Overrides: as asked, never watched.
        for (name, first) in [("gl", gl), ("d3d", d3d), ("warp", warp)] {
            let p = plan(None, Some(name), k(true, true, true));
            assert_eq!(p.attempts[0], first);
            assert!(!p.watched());
        }
        // The files' names (an older MDM's direct3d-failed.txt and #835's opengl-unfit.txt count).
        if let Some((starting, failed)) = Way::Card.files() {
            assert!(starting.ends_with("direct3d-starting"));
            assert!(failed.ends_with("direct3d-failed.txt"));
        }
        if let Some((_, failed)) = Way::Software.files() {
            assert!(failed.ends_with("direct3d-software-failed.txt"));
        }
        if let Some((starting, failed)) = Way::OpenGl.files() {
            assert!(starting.ends_with("opengl-starting"));
            assert!(failed.ends_with("opengl-unfit.txt"));
        }
        assert_eq!(warp.name(), "Direct3D 12 (WARP)");
    }

    /// Where OpenGL is the only API (Windows 7's build, #2651), Mesa's llvmpipe downloaded:
    /// first once OpenGL is known not to draw MDM, else after OpenGL (a fresh start then); not
    /// downloaded, or failed here: OpenGL alone. Its starts, and OpenGL's not known to fail, are
    /// watched (their failures bring llvmpipe). Checked on every build: the rules are its own.
    #[test]
    fn opengl_only_draws_with_llvmpipe_once_opengl_failed() {
        let (gl, mesa) = (Attempt::OpenGl, Attempt::Llvmpipe);
        let known = |gl_failed, llvmpipe, llvmpipe_failed| Known {
            gl_failed,
            llvmpipe,
            llvmpipe_failed,
            ..NONE
        };
        let ways = |k: Known| with_llvmpipe_gl_only(vec![gl], k);
        let watched = |ways: &[Attempt], k: Known| -> Vec<Attempt> {
            ways.iter()
                .copied()
                .filter(|&a| watchable(ways, a, k, true))
                .collect()
        };
        // No graphics driver (Windows' own OpenGL 1.1 failed, remembered), llvmpipe here.
        let k = known(true, true, false);
        assert_eq!(ways(k), [mesa, gl]);
        assert_eq!(watched(&ways(k), k), [mesa]);
        // OpenGL not known to fail (a driver installed since, or its failure forgotten): OpenGL
        // first, watched, llvmpipe after it.
        let k = known(false, true, false);
        assert_eq!(ways(k), [gl, mesa]);
        assert_eq!(watched(&ways(k), k), [gl]);
        // llvmpipe not downloaded: OpenGL alone, watched until it failed (its failure is what
        // the offer and the next start's plan go by).
        let k = known(false, false, false);
        assert_eq!(ways(k), [gl]);
        assert_eq!(watched(&ways(k), k), [gl]);
        let k = known(true, false, false);
        assert_eq!(ways(k), [gl]);
        assert!(watched(&ways(k), k).is_empty());
        // llvmpipe failed here: OpenGL alone, as before.
        let k = known(true, true, true);
        assert_eq!(ways(k), [gl]);
        // The override's llvmpipe isn't doubled.
        assert_eq!(
            with_llvmpipe_gl_only(vec![mesa, gl], known(true, true, false)),
            [mesa, gl]
        );
    }

    /// Windows 7's build itself (no `gpu`): its plan, as the rules above make it.
    #[cfg(all(windows, not(gpu)))]
    #[test]
    fn windows_7_plans_llvmpipe_once_opengl_failed() {
        let (gl, mesa) = (Attempt::OpenGl, Attempt::Llvmpipe);
        let k = Known {
            gl_failed: true,
            llvmpipe: true,
            ..NONE
        };
        let p = plan(None, None, k);
        assert_eq!(p.attempts, [mesa, gl]);
        assert_eq!(p.watch, [mesa]);
        assert_eq!(p.because, Because::OpenGlUnfit);
        let p = plan(None, None, NONE);
        assert_eq!(p.attempts, [gl]);
        assert_eq!(p.watch, [gl]);
        // The override: llvmpipe, then OpenGL, never watched.
        let p = plan(None, Some("llvmpipe"), k);
        assert_eq!(p.attempts, [mesa, gl]);
        assert!(!p.watched());
    }

    /// Windows, Mesa's llvmpipe downloaded (#476): it draws before WARP, watched, wherever
    /// Windows' own OpenGL doesn't start before it in the same start; once it failed here, WARP
    /// draws as before. Overrides as asked.
    #[cfg(all(gpu, windows))]
    #[test]
    fn windows_draws_with_llvmpipe_before_warp() {
        let (d3d, warp, gl, any, mesa) = (
            Attempt::Gpu(Adapters::Hardware),
            Attempt::Gpu(Adapters::Software),
            Attempt::OpenGl,
            Attempt::Gpu(Adapters::Any),
            Attempt::Llvmpipe,
        );
        let with = |card, soft, opengl| Known {
            llvmpipe: true,
            ..k(card, soft, opengl)
        };
        // No graphics card's driver, OpenGL known not to draw MDM (Windows' own 1.1): llvmpipe,
        // watched, then WARP, then OpenGL.
        let p = plan(Some(Api::Direct3D), None, with(true, false, true));
        assert_eq!(p.attempts, [mesa, warp, gl]);
        assert_eq!(p.watch, [mesa, warp]);
        // OpenGL chosen, the same computer: the same.
        let p = plan(Some(Api::OpenGl), None, with(true, false, true));
        assert_eq!(p.attempts, [mesa, warp, gl]);
        // A card with Direct3D 12 whose OpenGL can't draw MDM: the card first, still.
        let p = plan(Some(Api::Direct3D), None, with(false, false, true));
        assert_eq!(p.attempts, [d3d, mesa, warp, gl]);
        // Windows' own OpenGL tried before WARP (nothing known yet, or after its time to be passed
        // over): not llvmpipe, which can't take its place in that start.
        for known in [with(false, false, false), with(true, false, false)] {
            let p = plan(Some(Api::Direct3D), None, known);
            assert!(!p.attempts.contains(&mesa), "{:?}", p.attempts);
        }
        // llvmpipe failed here: WARP as before.
        let failed = Known {
            llvmpipe_failed: true,
            ..with(true, false, true)
        };
        let p = plan(Some(Api::Direct3D), None, failed);
        assert_eq!(p.attempts, [warp, gl]);
        // Not downloaded: as before.
        assert_eq!(
            plan(Some(Api::Direct3D), None, k(true, false, true)).attempts,
            [warp, gl]
        );
        // The override: llvmpipe, then WARP and OpenGL, never watched; another one leaves it out.
        let p = plan(None, Some("llvmpipe"), with(true, false, true));
        assert_eq!(p.attempts, [mesa, warp, gl]);
        assert!(!p.watched());
        assert_eq!(
            plan(None, Some("warp"), with(true, false, true)).attempts,
            [warp, gl]
        );
        assert_eq!(
            plan(None, Some("gl"), with(true, false, true)).attempts,
            [gl, any]
        );
        // Its name, its files, and what the crash report's window reads back.
        assert_eq!(mesa.name(), LLVMPIPE_NAME);
        assert_eq!(mesa.api(), Api::OpenGl);
        assert!(drew_with_llvmpipe(&format!(
            "{LLVMPIPE_NAME} on llvmpipe (LLVM 23.1.6, 256 bits) (4.6 Mesa 26.3.1) — the default here"
        )));
        assert!(!drew_with_llvmpipe(
            "OpenGL on NVIDIA GeForce RTX 4060/PCIe/SSE2 (4.6.0)"
        ));
        if let Some((starting, failed)) = Way::Llvmpipe.files() {
            assert!(starting.ends_with("llvmpipe-starting"));
            assert!(failed.ends_with("llvmpipe-failed.txt"));
        }
        // Mesa's own DLLs count as OpenGL's driver in a freeze's or a crash's stack.
        let stack = [
            Some("libgallium_wgl.dll"),
            Some("misterdownloadmanager.exe"),
        ];
        assert_eq!(
            gl_driver_frame(stack, None).as_deref(),
            Some("libgallium_wgl.dll")
        );
    }

    /// Linux and macOS: no OpenGL start watched, no OpenGL failure remembered (#847 is Windows').
    #[cfg(all(gpu, not(windows)))]
    #[test]
    fn linux_and_macos_watch_no_opengl() {
        let api = GPU.unwrap_or(Api::OpenGl);
        let card = Attempt::Gpu(Adapters::Hardware);
        assert_eq!(plan(Some(api), None, NONE).watch, [card]);
        assert!(!plan(Some(Api::OpenGl), None, NONE).watched());
        assert!(!plan(Some(api), None, k(true, false, false)).watched());
    }

    /// A freeze's window thread inside Direct3D 12's driver (#807's stack), and not in the
    /// program's own code, WARP, or OpenGL's driver (#847).
    #[test]
    fn a_freeze_inside_a_direct3d_12_driver() {
        let mdm = "misterdownloadmanager.exe";
        let at = |m: &[&'static str]| m.iter().map(|m| Some(*m)).collect::<Vec<_>>();
        let intel = at(&[
            "ntdll.dll",
            "D3D12Core.dll",
            "igd12um64xel.dll",
            "D3D12Core.dll",
            "D3D12.dll",
            mdm,
        ]);
        assert_eq!(d3d_driver_frame(intel).as_deref(), Some("D3D12Core.dll"));
        let nvidia = at(&["ntdll.dll", "nvwgf2umx.dll", mdm]);
        assert_eq!(d3d_driver_frame(nvidia).as_deref(), Some("nvwgf2umx.dll"));
        let amd = vec![None, Some("amdxc64.dll"), Some("dxgi.dll"), Some(mdm)];
        assert_eq!(d3d_driver_frame(amd).as_deref(), Some("amdxc64.dll"));
        for stack in [
            at(&["ntdll.dll", "user32.dll", mdm, "d3d12.dll"]),
            at(&["ntdll.dll", "d3d10warp.dll", mdm]),
            at(&["ntdll.dll", "ig9icd64.dll", "opengl32.dll", mdm]),
            vec![None, None],
        ] {
            assert_eq!(d3d_driver_frame(stack), None);
        }
    }

    /// A freeze's window thread in wgpu's own wait for the graphics card (#3345, #562: the frames
    /// as their reports have them), and not in a wait of MDM's own, another program's hook, or a
    /// report without function names (#2729).
    #[test]
    fn a_freeze_in_wgpus_wait_for_the_card() {
        let mdm = "misterdownloadmanager.exe";
        let stack = |above: &[&'static str], functions: &[&'static str]| {
            let above = above.iter().map(|m| (Some(*m), None));
            let own = functions.iter().map(|f| (Some(mdm), Some(*f)));
            above.chain(own).collect::<Vec<_>>()
        };
        let waits = ["ntdll.dll", "KERNELBASE.dll"];
        let maintain = "wgpu_core::device::resource::Device::maintain()";
        for f in [
            // #3345, #562: word for word, with their `()`.
            "wgpu_hal::dynamic::device::impl$0::wait<wgpu_hal::dx12::Device>()",
            "wgpu_hal::dynamic::surface::impl$0::acquire_texture<wgpu_hal::dx12::Surface>()",
            // A build from source's report, word for word.
            "wgpu_hal::dx12::device::impl$1::wait()",
            // Not seen in a report: wgpu's other waits (the next image, a surface configured
            // again, a queue emptied), and a name that lists its arguments, as others there do.
            "wgpu_hal::dx12::SwapChain::wait()",
            "wgpu_hal::dx12::Device::wait_for_present_queue_idle()",
            "wgpu_hal::dynamic::surface::impl$0::configure<wgpu_hal::dx12::Surface>()",
            "wgpu_hal::dynamic::queue::impl$0::wait_for_idle<wgpu_hal::dx12::Queue>()",
            "wgpu_hal::dx12::device::impl$1::wait(wgpu_hal::dx12::Device*, wgpu_hal::dx12::Fence*)",
        ] {
            assert_eq!(
                d3d_wait_frame(stack(&waits, &[f, maintain])).as_deref(),
                Some("wgpu's wait for the graphics card"),
                "{f}"
            );
        }
        // Windows' wait function called through its Rust binding (a build from source).
        let bound = [
            // platform-calls-ok: a function's name as a report has it, not a call
            "windows::Win32::System::Threading::WaitForSingleObject()",
            "wgpu_hal::dx12::device::impl$1::wait()",
        ];
        assert!(d3d_wait_frame(stack(&waits, &bound)).is_some());

        let device_wait = "wgpu_hal::dynamic::device::impl$0::wait<wgpu_hal::dx12::Device>()";
        for (above, functions) in [
            // MDM's own waits, wgpu's frames below them or not.
            (
                &waits[..],
                &["std::thread::functions::sleep()", device_wait][..],
            ),
            (
                &waits,
                &[
                    "mdm_app::help::About::show(egui::context::Context*)",
                    device_wait,
                ],
            ),
            // Its arguments name the card's wait, not itself.
            (
                &waits,
                &["mdm_app::app::App::wait(wgpu_hal::dx12::Device*)"],
            ),
            (
                &waits,
                &["wgpu_hal::vulkan::Queue::wait(wgpu_hal::dx12::Fence*)"],
            ),
            (
                &waits,
                &["std::sys::sync::mutex::futex::Mutex::lock_contended()"],
            ),
            // A lock of wgpu's, not the card.
            (
                &waits,
                &[
                    "parking_lot::raw_rwlock::RawRwLock::lock_exclusive_slow()",
                    "wgpu_hal::dynamic::surface::impl$0::acquire_texture<wgpu_hal::dx12::Surface>()",
                ],
            ),
            (&waits, &[maintain]),
            // Other work of wgpu's, and another API's wait.
            (&waits, &["wgpu_hal::dx12::Device::create_buffer()"]),
            (
                &waits,
                &["wgpu_hal::dynamic::device::impl$0::wait<wgpu_hal::vulkan::Device>()"],
            ),
            // Running in the function itself, not waiting in Windows.
            (&[], &[device_wait]),
            // Another program's hook on Windows' wait.
            (
                &["ntdll.dll", "KERNELBASE.dll", "RTSSHooks64.dll"],
                &[device_wait],
            ),
            (&["ntdll.dll", "bdcam64.dll"], &[device_wait]),
        ] {
            assert_eq!(
                d3d_wait_frame(stack(above, functions)),
                None,
                "{above:?} {functions:?}"
            );
        }
        // Without the symbols: modules only.
        let bare = waits.iter().chain([&mdm]).map(|m| (Some(*m), None));
        assert_eq!(d3d_wait_frame(bare), None);
        assert_eq!(d3d_wait_frame([(None, None), (None, None)]), None);
    }

    /// The names of Rust's own style, whose type comes first in angle brackets (`<T as Trait>::f`):
    /// the function is after them, with or without arguments.
    #[test]
    fn a_wait_for_the_card_named_by_its_trait() {
        for f in [
            "<wgpu_hal::dx12::Device as wgpu_hal::Device>::wait",
            "<wgpu_hal::dx12::Device as wgpu_hal::Device>::wait()",
            "<wgpu_hal::dx12::Device as wgpu_hal::Device>::wait(wgpu_hal::dx12::Fence*)",
        ] {
            assert!(dx12_wait(f), "{f}");
        }
        for f in [
            "<wgpu_hal::dx12::Device as wgpu_hal::Device>::create_buffer()",
            "<wgpu_hal::vulkan::Device as wgpu_hal::Device>::wait()",
        ] {
            assert!(!dx12_wait(f), "{f}");
        }
    }

    /// A crashed thread inside a card maker's Direct3D 12 driver, as #3292's report has it, and
    /// not under another program's hook (#2926), on WARP, or in MDM's own code.
    #[test]
    fn a_crash_inside_a_direct3d_12_driver() {
        let mdm = "misterdownloadmanager.exe";
        let at = |modules: &[&'static str]| {
            modules
                .iter()
                .map(|m| (*m != "?").then_some(*m))
                .collect::<Vec<_>>()
        };
        for (stack, driver) in [
            // #3292: GeForce MX250, showing a frame.
            (
                at(&[
                    "nvwgf2umx.dll",
                    "nvwgf2umx.dll",
                    "D3D12Core.dll",
                    "dxgi.dll",
                    "dxgi.dll",
                    mdm,
                    "user32.dll",
                    "comctl32.dll",
                    mdm,
                ]),
                "nvwgf2umx.dll",
            ),
            // Windows' heap or runtime called by the driver; Direct3D's called back by it.
            (
                at(&["ntdll.dll", "ucrtbase.dll", "amdxc64.dll", "D3D12.dll", mdm]),
                "amdxc64.dll",
            ),
            (
                at(&["D3D12Core.dll", "igd12um64xel.dll", "D3D12Core.dll", mdm]),
                "igd12um64xel.dll",
            ),
            // The driver jumped to a bad address; a thread of the driver's own; its compiler.
            (at(&["?", "nvwgf2umx.dll", mdm]), "nvwgf2umx.dll"),
            (
                at(&["NVWGF2UMX.DLL", "kernel32.dll", "ntdll.dll"]),
                "NVWGF2UMX.DLL",
            ),
            (
                at(&["igc64.dll", "igd12umd64.dll", "D3D12Core.dll", mdm]),
                "igd12umd64.dll",
            ),
        ] {
            assert_eq!(
                d3d_crash_frame(stack.clone()).as_deref(),
                Some(driver),
                "{stack:?}"
            );
        }
        for stack in [
            // #2926: Bandicam's hook on the way to the frame's present jumped to 0x0.
            at(&[
                "?",
                "bdcam64.dll",
                "bdcam64.dll",
                "dxgi.dll",
                "D3D12Core.dll",
                "bdcam64.dll",
                mdm,
            ]),
            // A hook between MDM and the driver, or above it.
            at(&[
                "nvwgf2umx.dll",
                "D3D12Core.dll",
                "dxgi.dll",
                "RTSSHooks64.dll",
                mdm,
            ]),
            at(&["nvspcap64.dll", "nvwgf2umx.dll", "D3D12Core.dll", mdm]),
            at(&["?", "dxgi.dll", "nvwgf2umx.dll", mdm]),
            // Direct3D's own code with no driver above MDM's.
            at(&["D3D12Core.dll", "dxgi.dll", mdm]),
            // WARP, OpenGL's driver, MDM's own crash, nothing known.
            at(&["d3d10warp.dll", "D3D12Core.dll", mdm]),
            at(&["nvoglv64.dll", "opengl32.dll", mdm]),
            at(&[mdm, "nvwgf2umx.dll"]),
            at(&["ntdll.dll", mdm, "nvwgf2umx.dll", "D3D12Core.dll"]),
            at(&["?", "?"]),
        ] {
            assert_eq!(d3d_crash_frame(stack.clone()), None, "{stack:?}");
        }
    }

    /// A crash or a freeze inside a driver before the first frame is one failure: the crash
    /// report's window remembered it, and the marker that start left behind doesn't count it
    /// again. A later start's marker does count.
    #[test]
    fn a_start_already_remembered_is_not_counted_twice() {
        let t0 = 1_763_000_000;
        for why in [Why::CrashedInDriver, Why::FrozeInDriver] {
            let f = failed(why, t0, 1);
            assert!(already_noted(Some(&f), t0 - 5), "{why:?}");
            assert!(!already_noted(Some(&f), t0 + 5), "{why:?}");
        }
        assert!(!already_noted(Some(&failed(Why::LostTwice, t0, 1)), t0 - 5));
        assert!(!already_noted(None, t0));
    }

    /// The software OpenGLs are told by their renderer's name; a card's isn't one (#2637).
    #[test]
    fn software_opengls_are_told_by_name() {
        for n in [
            "llvmpipe (LLVM 23.1.6, 256 bits)",
            "softpipe",
            "GDI Generic",
        ] {
            assert!(software_gl(n), "{n}");
        }
        for n in [
            "NVIDIA GeForce RTX 4060/PCIe/SSE2",
            "Intel(R) HD Graphics 4000",
            "AMD Radeon RX 6500 XT",
        ] {
            assert!(!software_gl(n), "{n}");
        }
    }

    /// A freeze's window thread inside OpenGL's driver, as #847's reports show it, and not
    /// anywhere else.
    #[test]
    fn a_freeze_inside_an_opengl_driver() {
        let at = |modules: &[&'static str]| modules.iter().map(|m| Some(*m)).collect::<Vec<_>>();
        let mdm = "misterdownloadmanager.exe";
        // Intel HD 5500 (#871), AMD (#860), Windows' own OpenGL showing a frame, NVIDIA: above
        // MDM's own code.
        for (stack, driver) in [
            (
                at(&["win32u.dll", "ig8icd64.dll", "opengl32.dll", mdm]),
                "ig8icd64.dll",
            ),
            (
                at(&["ntdll.dll", "atio6axx.dll", "opengl32.dll", mdm]),
                "atio6axx.dll",
            ),
            (
                at(&["ntdll.dll", "opengl32.dll", "gdi32full.dll", mdm]),
                "opengl32.dll",
            ),
            (at(&["ntdll.dll", "nvoglv64.dll", mdm]), "nvoglv64.dll"),
            (at(&["kernelbase.dll", "IG9ICD64.DLL", mdm]), "IG9ICD64.DLL"),
        ] {
            assert_eq!(gl_driver_frame(stack, None).as_deref(), Some(driver));
        }
        // MDM's own code stuck (opengl32.dll lower down, handling the window's messages, as in
        // every OpenGL window), Direct3D's drivers, unknown frames: not OpenGL's.
        for stack in [
            at(&[
                "ntdll.dll",
                "kernelbase.dll",
                mdm,
                "user32.dll",
                "opengl32.dll",
                mdm,
            ]),
            at(&["ntdll.dll", "nvwgf2umx.dll", "d3d12core.dll", mdm]),
            vec![None, None],
            // Direct3D 11 counts for a crash only (gl_crash_frame), never for a freeze.
            vec![Some("d3d11.dll"), None],
        ] {
            assert_eq!(gl_driver_frame(stack, None), None);
        }
        // A test copy's stall (MDM_TEST_GL_STALL): MDM's own code counts.
        let stall = at(&["ntdll.dll", "kernelbase.dll", mdm, "opengl32.dll"]);
        assert_eq!(
            gl_driver_frame(stall, Some("MDM_TEST_GL_STALL")).as_deref(),
            Some("MDM_TEST_GL_STALL")
        );
    }

    /// A crashed thread inside OpenGL's driver, as the crash reports of #1659 show it (their
    /// stacks' modules as the reports list them, `?` a frame of no known module), and not
    /// anywhere else.
    #[test]
    fn a_crash_inside_an_opengl_driver() {
        let mdm = "misterdownloadmanager.exe";
        let at = |modules: &[&'static str]| {
            modules
                .iter()
                .map(|m| (*m != "?").then_some(*m))
                .collect::<Vec<_>>()
        };
        // #1205 (RTX 4060 Laptop) and #1939 (RTX 5060 Laptop), NVIDIA 621.24: a thread of
        // Direct3D 11's, which shows OpenGL's frames on a laptop with two graphics chips.
        let d3d11 = at(&["d3d11.dll", "?"]);
        // #1658: Intel UHD Graphics 600, a driver thread jumping to 0x150.
        let intel = at(&[
            "?",
            "ig9icd64.dll",
            "KERNELBASE.dll",
            "ig9icd64.dll",
            "kernel32.dll",
            "ntdll.dll",
            "KERNELBASE.dll",
        ]);
        // #1759: AMD Radeon, the window thread inside atio6axx.dll from a window message.
        let amd = at(&[
            "atio6axx.dll",
            "atio6axx.dll",
            "atio6axx.dll",
            "atio6axx.dll",
            "atio6axx.dll",
            "user32.dll",
            "user32.dll",
            "user32.dll",
            "user32.dll",
            "user32.dll",
            "ntdll.dll",
            "atio6axx.dll",
            "user32.dll",
            "win32u.dll",
            "ntdll.dll",
            "win32u.dll",
            "ntdll.dll",
            "atio6axx.dll",
            "ntdll.dll",
            "uxtheme.dll",
            "uxtheme.dll",
            "uxtheme.dll",
            "uxtheme.dll",
        ]);
        // #2117: ATI Radeon HD 4600 (no Direct3D 12), an access violation inside atio6axx.dll
        // as the frame was shown; the stack scan finds MDM's own frames below the driver's.
        let radeon_hd = at(&[
            "atio6axx.dll",
            "?",
            "atio6axx.dll",
            "ntdll.dll",
            "apphelp.dll",
            "atio6axx.dll",
            "KERNELBASE.dll",
            "gdi32full.dll",
            "opengl32.dll",
            "atio6axx.dll",
            mdm,
            "atio6axx.dll",
            "opengl32.dll",
            "d3d11.dll",
            "gdi32full.dll",
            mdm,
        ]);
        for (stack, driver) in [
            (d3d11.clone(), "d3d11.dll"),
            (at(&["D3D11.DLL"]), "D3D11.DLL"),
            (intel, "ig9icd64.dll"),
            (amd, "atio6axx.dll"),
            (radeon_hd, "atio6axx.dll"),
            (at(&["nvoglv64.dll", "opengl32.dll", mdm]), "nvoglv64.dll"),
        ] {
            assert_eq!(gl_crash_frame(stack, None).as_deref(), Some(driver));
        }
        for stack in [
            // Direct3D 11 called by MDM's own code (its .exe below or above it): MDM's.
            at(&["d3d11.dll", mdm]),
            at(&["d3d11.dll", "?", "user32.dll", mdm]),
            at(&[mdm, "d3d11.dll"]),
            // Direct3D 11 under another module first: not the driver's thread of its own.
            at(&["ntdll.dll", "d3d11.dll", "?"]),
            // MDM's own crash, Direct3D 12's driver, nothing known.
            at(&[mdm, "opengl32.dll"]),
            at(&["nvwgf2umx.dll", "d3d12core.dll", mdm]),
            at(&["?", "?"]),
        ] {
            assert_eq!(gl_crash_frame(stack, None), None);
        }
        // A test copy's crash (MDM_TEST_GL_CRASH): MDM's own code counts, named by the test.
        assert_eq!(
            gl_crash_frame(at(&[mdm, "user32.dll"]), Some("MDM_TEST_GL_CRASH")).as_deref(),
            Some("MDM_TEST_GL_CRASH")
        );
        assert_eq!(
            gl_crash_frame(d3d11, Some("MDM_TEST_GL_CRASH")).as_deref(),
            Some("d3d11.dll")
        );
    }

    /// Windows' plans are what they were before Vulkan and Metal (#206): the same attempts for
    /// every setting, failure and override.
    #[cfg(all(windows, gpu))]
    #[test]
    fn windows_plans_unchanged() {
        let d3d = Attempt::Gpu(Adapters::Hardware);
        let any = Attempt::Gpu(Adapters::Any);
        let warp = Attempt::Gpu(Adapters::Software);
        let gl = Attempt::OpenGl;
        // Nothing chosen means Direct3D where it is the default (not on 32-bit Windows).
        for setting in [Some(Api::Direct3D)]
            .into_iter()
            .chain((DEFAULT == Api::Direct3D).then_some(None))
        {
            assert_eq!(plan(setting, None, NONE).attempts, [d3d, gl, warp]);
            assert_eq!(
                plan(setting, None, k(true, false, false)).attempts,
                [gl, any]
            );
        }
        assert_eq!(plan(Some(Api::OpenGl), None, NONE).attempts, [gl, any]);
        assert_eq!(
            plan(Some(Api::OpenGl), Some("D3D"), k(true, false, false)).attempts,
            [d3d, gl]
        );
        assert_eq!(plan(None, Some("warp"), NONE).attempts, [warp, gl]);
        // Another system's API asked for: the default (OpenGL on 32-bit Windows).
        let default = if DEFAULT == Api::Direct3D { d3d } else { gl };
        assert_eq!(plan(None, Some("vulkan"), NONE).attempts[0], default);
        // Its files keep their names.
        if let Some(f) = file(FAILED) {
            assert!(f.ends_with("direct3d-failed.txt"));
        }
        assert_eq!(
            Attempt::Gpu(Adapters::Software).name(),
            "Direct3D 12 (WARP)"
        );
    }

    /// An OpenGL that can't draw MDM (#835) is the last way, after the system's API on the card
    /// and on a software renderer; the order for any other card is unchanged (above).
    #[test]
    fn an_opengl_that_cant_draw_mdm_comes_last() {
        let gl = Attempt::OpenGl;
        let Some(api) = GPU else {
            // Nothing else to draw with: OpenGL, as before.
            assert_eq!(plan(None, None, k(true, false, true)).attempts, [gl]);
            return;
        };
        let card = Attempt::Gpu(Adapters::Hardware);
        let any = Attempt::Gpu(Adapters::Any);
        let soft = Attempt::Gpu(Adapters::Software);
        // The system's API chosen, never failed: the card, watched, then its software renderer
        // before OpenGL.
        let p = plan(Some(api), None, k(false, false, true));
        assert_eq!(p.attempts, [card, soft, gl]);
        assert!(p.watched() && p.gl_checked);
        assert_eq!(p.because, Because::Chosen);
        // ... failed on the card here (#835: no Direct3D 12 driver): the software renderer
        // (WARP) first, watched, OpenGL only if that can't start.
        let p = plan(Some(api), None, k(true, false, true));
        assert_eq!(p.attempts, [soft, gl]);
        assert_eq!(p.watch, [soft]);
        assert_eq!(p.because, Because::OpenGlUnfit);
        // ... and on the software renderer too: OpenGL first, nothing else drew; not watched
        // again (its failure is known: no start again and again).
        let p = plan(Some(api), None, k(true, true, true));
        assert_eq!(p.attempts, [gl, any]);
        assert!(!p.watched());
        // OpenGL chosen: the system's API instead, on the card if there is one.
        let p = plan(Some(Api::OpenGl), None, k(false, false, true));
        assert_eq!(p.attempts, [any, gl]);
        assert_eq!(p.because, Because::OpenGlUnfit);
        assert_eq!(
            plan(Some(Api::OpenGl), None, k(true, false, true)).attempts,
            [soft, gl]
        );
        // Nothing chosen: as the default's own choice.
        assert_eq!(plan(None, None, k(true, false, true)).attempts, [soft, gl]);
        let fresh = if DEFAULT == api {
            vec![card, soft, gl]
        } else {
            vec![any, gl]
        };
        assert_eq!(plan(None, None, k(false, false, true)).attempts, fresh);
        // An override still has it, and isn't checked.
        let p = plan(None, Some("gl"), k(true, false, true));
        assert_eq!(p.attempts, [gl, any]);
        assert!(!p.gl_checked);
        assert!(plan(None, None, NONE).gl_checked);
        // Not known: the plans above, unchanged for every other card.
        assert_eq!(
            plan(Some(api), None, k(true, false, false)).attempts,
            [gl, any]
        );
    }

    /// The rule: on Windows, OpenGL older than 3.0 can't draw MDM (#835: 2.1 drew garbage);
    /// elsewhere every version is kept.
    #[test]
    fn opengl_older_than_3_cant_draw_mdm_on_windows() {
        let v = |major, minor| GlVersion {
            major,
            minor,
            embedded: false,
        };
        assert_eq!(
            gl_unfit(v(2, 1), true).as_deref(),
            Some("OpenGL 2.1 is older than 3.0")
        );
        assert!(gl_unfit(v(1, 1), true).is_some(), "Windows' own OpenGL 1.1");
        for ok in [v(3, 0), v(3, 3), v(4, 6)] {
            assert_eq!(gl_unfit(ok, true), None);
        }
        for any in [v(1, 1), v(2, 1), v(4, 6)] {
            assert_eq!(gl_unfit(any, false), None);
        }
    }

    #[test]
    fn override_from_the_command_line() {
        let a = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(overridden(&a("/renderer d3d")).as_deref(), Some("d3d"));
        assert_eq!(
            overridden(&a("--renderer warp /n")).as_deref(),
            Some("warp")
        );
    }

    #[test]
    fn settings_names() {
        for (api, name) in [
            (Api::OpenGl, "opengl"),
            (Api::Direct3D, "direct3d"),
            (Api::Vulkan, "vulkan"),
            (Api::Metal, "metal"),
        ] {
            let json = format!("\"{name}\"");
            assert_eq!(serde_json::to_string(&api).unwrap(), json);
            assert_eq!(serde_json::from_str::<Api>(&json).unwrap(), api);
        }
    }

    #[test]
    fn failure_reasons_in_their_file() {
        for why in Why::ALL {
            let text = format!("{}\nsome details", why.key());
            assert_eq!(Why::read(&text, Why::Other), (why, "some details"));
        }
        // The files of test builds before 0.5.0 on Windows: one line of details.
        let old = "Direct3D drew no first frame within 10 s";
        assert_eq!(Why::read(old, Why::Other), (Why::Other, old));
        assert_eq!(Why::read("  \n", Why::Other), (Why::Other, ""));
        // #835's opengl-unfit.txt: one line, the only reason it knew.
        let unfit = "OpenGL 2.1 is older than 3.0 (Intel HD Graphics)";
        assert_eq!(Why::read(unfit, Why::TooOld), (Why::TooOld, unfit));
    }

    /// A failure file, as this version writes it and as older ones did (#1205).
    #[test]
    fn failure_files_old_and_new() {
        // 0.5.2's, the reporter's (#1205): a reason, one line of details; its time is the file's.
        let old = "no-first-frame\nDirect3D 12 drew no first frame within 10 s (11 s after start)";
        let f = Failure::read(old, Why::Other, 1_000);
        assert_eq!(f.why, Why::NoFirstFrame);
        assert_eq!(
            f.details,
            "Direct3D 12 drew no first frame within 10 s (11 s after start)"
        );
        assert_eq!(
            (f.when, f.tries, f.at_login, f.busy),
            (1_000, 1, false, false)
        );
        assert_eq!((f.adapter, f.drivers, f.drew), (None, None, None));
        // Test builds before 0.5.0 and #835's: one line, the older reason.
        let unfit = Failure::read("OpenGL 2.1 is older than 3.0 (Intel)", Why::TooOld, 5);
        assert_eq!(unfit.why, Why::TooOld);
        assert_eq!(unfit.details, "OpenGL 2.1 is older than 3.0 (Intel)");
        // This version's: every field, read back as written.
        let f = Failure {
            why: Why::NoFirstFrame,
            details: "Direct3D 12 drew no first frame\nwithin 10 s".into(),
            when: 1_763_000_000,
            tries: 3,
            at_login: true,
            busy: true,
            adapter: Some("NVIDIA GeForce RTX 4060 Laptop GPU".into()),
            driver: Some("32.0.15.6224".into()),
            drivers: Some("NVIDIA GeForce RTX 4060 Laptop GPU 32.0.15.6224".into()),
            drew: Some(1_763_000_100),
            early: Some(1_763_000_050),
        };
        let text = f.text();
        // An older MDM reads its first two lines as before.
        assert_eq!(Why::read(&text, Why::Other).0, Why::NoFirstFrame, "{text}");
        assert!(text.lines().nth(1).unwrap().starts_with("Direct3D 12 drew"));
        let back = Failure::read(&text, Why::Other, 0);
        assert_eq!(
            back,
            Failure {
                details: "Direct3D 12 drew no first frame within 10 s".into(),
                ..f
            }
        );
        // Fields it doesn't know, or can't read, are details or left as they were.
        let odd = Failure::read("ended-early\nsome=thing\ntries=x\nwhen=", Why::Other, 7);
        assert_eq!(
            (odd.details.as_str(), odd.tries, odd.when),
            ("some=thing", 1, 7)
        );
    }

    /// A failure's file, made for the rules' tests.
    fn failed(why: Why, when: u64, tries: u32) -> Failure {
        Failure {
            why,
            details: String::new(),
            when,
            tries,
            at_login: false,
            busy: false,
            adapter: None,
            driver: None,
            drivers: Some("Card 1.0".into()),
            drew: None,
            early: None,
        }
    }

    /// When a way that failed here is tried again (#1205): after a driver update, after a while
    /// that depends on the reason (twice as long at each try again that failed), at the next
    /// start for a busy login's late first frame; never by time for an OpenGL too old.
    #[test]
    fn a_failure_is_tried_again_after_a_driver_update_or_a_while() {
        let t0 = 1_763_000_000;
        let pass = |v: Verdict| matches!(v, Verdict::Pass(_));
        // A driver update (or another card) tries it again at once, whatever the reason.
        for why in Why::ALL {
            let f = failed(why, t0, 1);
            assert!(pass(verdict(&f, t0 + 60, Some("Card 1.0"))), "{why:?}");
            assert_eq!(
                verdict(&f, t0 + 60, Some("Card 1.1")),
                Verdict::Retry(Retry::Drivers),
                "{why:?}"
            );
            // Drivers unknown, now or then: no change seen.
            assert!(pass(verdict(&f, t0 + 60, None)));
            let older = Failure {
                drivers: None,
                ..f.clone()
            };
            assert!(pass(verdict(&older, t0 + 60, Some("Card 1.1"))));
        }
        // By time: a week for what can pass, a month for what rarely does, never for too old.
        let week = 7 * DAY;
        for (why, first) in [
            (Why::NoFirstFrame, Some(week)),
            (Why::EndedEarly, Some(week)),
            (Why::LostTwice, Some(week)),
            (Why::NoAdapter, Some(30 * DAY)),
            (Why::Other, Some(30 * DAY)),
            (Why::FrozeInDriver, Some(30 * DAY)),
            (Why::CrashedInDriver, Some(30 * DAY)),
            (Why::TooOld, None),
        ] {
            assert_eq!(wait(why, 1), first, "{why:?}");
            let f = failed(why, t0, 1);
            match first {
                Some(w) => {
                    assert_eq!(
                        verdict(&f, t0 + w - 1, None),
                        Verdict::Pass(Again {
                            since: t0,
                            at: Some(t0 + w),
                            on_update: true,
                            next_start: false
                        })
                    );
                    assert_eq!(verdict(&f, t0 + w, None), Verdict::Retry(Retry::Time));
                }
                None => assert!(pass(verdict(&f, t0 + 3650 * DAY, None))),
            }
        }
        // A try again that failed again waits twice as long, up to a limit: a way that fails
        // every time (#847) costs a bad start once a week, then two, four... three months.
        let waits: Vec<u64> = (1..=8)
            .map(|n| wait(Why::EndedEarly, n).unwrap() / DAY)
            .collect();
        assert_eq!(waits, [7, 14, 28, 56, 90, 90, 90, 90]);
        assert_eq!(wait(Why::FrozeInDriver, 3), Some(120 * DAY));
        assert_eq!(wait(Why::FrozeInDriver, 9), Some(180 * DAY));
        assert_eq!(wait(Why::CrashedInDriver, 3), Some(120 * DAY));
        assert_eq!(wait(Why::CrashedInDriver, 9), Some(180 * DAY));
        assert_eq!(wait(Why::NoFirstFrame, u32::MAX), Some(90 * DAY));
        let twice = failed(Why::NoFirstFrame, t0, 2);
        assert!(pass(verdict(&twice, t0 + 13 * DAY, None)));
        assert_eq!(
            verdict(&twice, t0 + 14 * DAY, None),
            Verdict::Retry(Retry::Time)
        );
        // The clock: set back, still passed over; a failure remembered more than a day ahead of
        // it (the clock was wrong then) has waited.
        let f = failed(Why::NoFirstFrame, t0, 1);
        assert!(pass(verdict(&f, t0 - 3600, None)));
        assert_eq!(verdict(&f, t0 - 2 * DAY, None), Verdict::Retry(Retry::Time));
        // ... but an OpenGL too old waits for a driver update still.
        assert!(pass(verdict(
            &failed(Why::TooOld, t0, 1),
            t0 - 2 * DAY,
            None
        )));
        // Tried again, it drew (its failure comes later): tried again until it fails again.
        let drew = Failure {
            drew: Some(t0 + DAY),
            ..failed(Why::FrozeInDriver, t0, 1)
        };
        assert_eq!(
            verdict(&drew, t0 + DAY, None),
            Verdict::Retry(Retry::Drawing)
        );
    }

    /// One bad evening (#2729, a display failure: Direct3D 12 drew no first frame twice, then
    /// OpenGL once) left a good card on software drawing for a week and more. With both hardware
    /// ways passed over, the card is tried once more a few hours later, only once in a row.
    #[test]
    fn software_drawing_after_a_bad_evening_tries_the_card_early_once() {
        let t0 = 1_763_000_000;
        let gl = failed(Why::NoFirstFrame, t0 + 60, 1);
        for (why, tries) in [
            (Why::NoFirstFrame, 2),
            (Why::EndedEarly, 1),
            (Why::LostTwice, 1),
            (Why::FrozeInDriver, 1),
            (Why::CrashedInDriver, 1),
        ] {
            let card = failed(why, t0, tries);
            // By itself it is still passed over, for days (a week, 14 days, 30 days).
            assert!(
                matches!(verdict(&card, t0 + 5 * DAY, None), Verdict::Pass(_)),
                "{why:?}"
            );
            // Counted from the later of the two failures.
            assert_eq!(early_retry(&card, &gl), Some(t0 + 60 + EARLY), "{why:?}");
            let used = Failure {
                early: Some(t0 + DAY),
                ..card
            };
            assert_eq!(early_retry(&used, &gl), None, "{why:?}: once");
        }
        // The next morning is soon enough; the same evening's starts aren't.
        assert!((3_600..12 * 3_600).contains(&EARLY), "{EARLY}");
        // A card that can't start at all: nothing passing about it.
        for why in [Why::NoAdapter, Why::Other, Why::TooOld] {
            assert_eq!(early_retry(&failed(why, t0, 1), &gl), None, "{why:?}");
        }
    }

    /// #1974: the graphics card lost (a driver reset), MDM started again at once, and Direct3D 12
    /// found only WARP (OpenGL only Windows' own 1.1): that start's failures aren't remembered,
    /// nor an older MDM's from then counted. A failure on a normal start keeps its month, and
    /// every reason other than a start that can't start keeps its rules (#1659's crash inside
    /// the driver among them), right after a loss as well.
    #[test]
    fn a_failure_just_after_a_lost_card_is_not_remembered() {
        let lost = 1_795_000_000;
        // The card's loss (direct3d-lost), or OpenGL's (opengl-lost).
        let card = [Some(lost), None];
        let gl = [None, Some(lost)];
        // #1974: no hardware adapter in the same second, and OpenGL's 1.1 failing too.
        assert!(after_loss(Why::NoAdapter, lost, &card));
        assert!(after_loss(Why::Other, lost, &card));
        assert!(after_loss(Why::NoAdapter, lost + 1, &gl));
        // Up to 10 minutes on (a driver update can take that long).
        let within = LOST_AGAIN_WITHIN.as_secs();
        assert!(after_loss(Why::NoAdapter, lost + within - 1, &card));
        assert!(!after_loss(Why::NoAdapter, lost + within, &card));
        // A normal start: no loss, one long before, or one after the failure (a later loss
        // doesn't make an older failure the reset's).
        assert!(!after_loss(Why::NoAdapter, lost, &[None, None]));
        assert!(!after_loss(Why::NoAdapter, lost + DAY, &card));
        assert!(!after_loss(Why::NoAdapter, lost - 1, &card));
        assert!(!after_loss(Why::Other, lost - 1, &gl));
        // ... remembered, and passed over for its month, as before.
        let f = failed(Why::NoAdapter, lost + DAY, 1);
        assert_eq!(
            verdict(&f, lost + 2 * DAY, None),
            Verdict::Pass(Again {
                since: lost + DAY,
                at: Some(lost + 31 * DAY),
                on_update: true,
                next_start: false
            })
        );
        // Every other reason keeps its rules just after a loss: these start MDM again (a reset
        // that went on would start it again and again) or come after the first frame.
        for why in [
            Why::CrashedInDriver,
            Why::FrozeInDriver,
            Why::LostTwice,
            Why::NoFirstFrame,
            Why::EndedEarly,
            Why::TooOld,
        ] {
            assert!(!after_loss(why, lost, &[Some(lost), Some(lost)]), "{why:?}");
            assert!(!after_loss(why, lost + 1, &card), "{why:?}");
        }
        // #1659's crash inside OpenGL's driver: still a month, then two.
        assert_eq!(wait(Why::CrashedInDriver, 1), Some(30 * DAY));
        assert_eq!(wait(Why::CrashedInDriver, 2), Some(60 * DAY));
    }

    /// #1205: Direct3D 12's first frame late in the first minutes of a start with the session.
    /// MDM starts again at once with OpenGL (which still passes it over), and tries Direct3D 12
    /// again at the next start a few minutes on; late there again, it counts as any failure.
    #[test]
    fn a_busy_login_is_tried_again_at_the_next_start() {
        let t0 = 1_763_000_000;
        let grace = crate::crash::LOGIN_GRACE.as_secs();
        let login = Failure {
            at_login: true,
            ..failed(Why::NoFirstFrame, t0, 1)
        };
        assert_eq!(
            verdict(&login, t0 + 5, None),
            Verdict::Pass(Again {
                since: t0,
                at: Some(t0 + grace),
                on_update: true,
                next_start: true
            })
        );
        assert_eq!(
            verdict(&login, t0 + grace, None),
            Verdict::Retry(Retry::Login)
        );
        // Twice in a row: a week, as any late first frame.
        let again = Failure {
            tries: 2,
            ..login.clone()
        };
        assert!(matches!(
            verdict(&again, t0 + grace, None),
            Verdict::Pass(_)
        ));
        assert_eq!(
            verdict(&again, t0 + 14 * DAY, None),
            Verdict::Retry(Retry::Time)
        );
        // Only a late first frame: a start that ended before it, at login too, waits a week.
        let ended = Failure {
            at_login: true,
            ..failed(Why::EndedEarly, t0, 1)
        };
        assert!(matches!(
            verdict(&ended, t0 + grace, None),
            Verdict::Pass(_)
        ));
        // The plans: the start again passes Direct3D 12 over; the next one tries it first.
        let Some(api) = GPU else {
            return;
        };
        let known = |now| {
            k(
                matches!(verdict(&login, now, None), Verdict::Pass(_)),
                false,
                false,
            )
        };
        assert_eq!(
            plan(Some(api), None, known(t0 + 5)).attempts,
            [Attempt::OpenGl, Attempt::Gpu(Adapters::Any)]
        );
        assert_eq!(
            plan(Some(api), None, known(t0 + grace)).attempts,
            [
                Attempt::Gpu(Adapters::Hardware),
                Attempt::OpenGl,
                Attempt::Gpu(Adapters::Software)
            ]
        );
    }

    /// A first frame late while the processors were saturated (another program's work): MDM
    /// starts again at once with the next way, and tries the system's API again at the next
    /// start a few minutes on, as after a busy login; late there again, it counts as any failure.
    #[test]
    fn a_busy_computers_late_first_frame_is_tried_again_at_the_next_start() {
        let t0 = 1_763_000_000;
        let grace = crate::crash::LOGIN_GRACE.as_secs();
        let busy = Failure {
            busy: true,
            ..failed(Why::NoFirstFrame, t0, 1)
        };
        assert_eq!(
            verdict(&busy, t0 + 5, None),
            Verdict::Pass(Again {
                since: t0,
                at: Some(t0 + grace),
                on_update: true,
                next_start: true
            })
        );
        assert_eq!(
            verdict(&busy, t0 + grace, None),
            Verdict::Retry(Retry::Busy)
        );
        // Twice in a row: counted as any late first frame (the second in a row: two weeks).
        let again = Failure {
            tries: 2,
            ..busy.clone()
        };
        assert!(matches!(
            verdict(&again, t0 + grace, None),
            Verdict::Pass(_)
        ));
        assert!(matches!(
            verdict(&again, t0 + 7 * DAY, None),
            Verdict::Pass(_)
        ));
        assert_eq!(
            verdict(&again, t0 + 14 * DAY, None),
            Verdict::Retry(Retry::Time)
        );
        // Late on a computer with time to spare: a week, as before.
        let idle = failed(Why::NoFirstFrame, t0, 1);
        assert!(matches!(verdict(&idle, t0 + grace, None), Verdict::Pass(_)));
        // Only a late first frame: a start that ended before it waits a week, busy or not.
        let ended = Failure {
            busy: true,
            ..failed(Why::EndedEarly, t0, 1)
        };
        assert!(matches!(
            verdict(&ended, t0 + grace, None),
            Verdict::Pass(_)
        ));
        // Its words say so.
        assert!(busy.said(t0 + 5).contains("while the processors were busy"));
        // Its file keeps it; an older file has no such field.
        let back = Failure::read(&busy.text(), Why::Other, 0);
        assert!(back.busy);
        assert!(!Failure::read("no-first-frame\nlate", Why::Other, 0).busy);
    }

    /// How busy the processors were between two readings of their counters (#2729).
    #[cfg(gpu)]
    #[test]
    fn processors_busy_between_two_readings() {
        // 1000 units passed, 250 of them idle: 75 % busy.
        assert_eq!(busy_between((100, 1000), (350, 2000)), Some(0.75));
        assert_eq!(busy_between((0, 0), (0, 1000)), Some(1.0));
        assert_eq!(busy_between((0, 0), (1000, 1000)), Some(0.0));
        // Nothing passed, or counters that went back (no reading to trust): unknown.
        assert_eq!(busy_between((5, 10), (5, 10)), None);
        assert_eq!(busy_between((5, 10), (4, 20)), None);
        assert_eq!(busy_between((5, 10), (6, 9)), None);
        // More idle than all (counters read a moment apart): idle at most.
        assert_eq!(busy_between((0, 0), (12, 10)), Some(0.0));
        // This computer's own counters can be read, and tell something.
        let a = processor_times().expect("the processors' times");
        assert!(a.1 >= a.0, "{a:?}");
    }

    /// The first frame's watch (#2729): the API's time counts in full while the processors have
    /// time to spare, a sixth while they are saturated, so a busy computer's slow start isn't
    /// taken for the API failing, and a driver stuck in its first present is still caught.
    #[cfg(gpu)]
    #[test]
    fn the_first_frame_watch_weighs_a_saturated_computers_time() {
        use std::time::Duration;
        let s = |n: u64| Duration::from_secs(n);
        // Idle: late at 10 s, as before.
        let mut idle = FirstFrameWatch::default();
        for t in 1..=9 {
            idle.look(s(t), Some(0.2));
        }
        assert!(!idle.late());
        idle.look(s(10), Some(0.2));
        assert!(idle.late());
        assert!(!idle.busy());
        // Unknown (no counters): counted in full.
        let mut unknown = FirstFrameWatch::default();
        unknown.look(s(10), None);
        assert!(unknown.late() && !unknown.busy());
        // Saturated (the measured case: 4 to more than 10 s beside 64 busy threads): not late
        // at 10 s, nor at 59 s; a driver stuck that long is caught at a minute.
        let mut busy = FirstFrameWatch::default();
        for t in 1..=59 {
            busy.look(s(t), Some(0.99));
        }
        assert!(!busy.late());
        busy.look(s(60), Some(1.0));
        assert!(busy.late());
        assert!(busy.busy());
        // Just under the line counts in full.
        let mut almost = FirstFrameWatch::default();
        almost.look(s(10), Some(SATURATED - 0.01));
        assert!(almost.late());
        // 5 s idle + 30 s saturated = 10 s; most of it saturated.
        let mut mixed = FirstFrameWatch::default();
        mixed.look(s(5), Some(0.1));
        mixed.look(s(34), Some(0.95));
        assert!(!mixed.late());
        mixed.look(s(35), Some(0.95));
        assert_eq!(mixed.weighed(), s(10));
        assert!(mixed.late());
        assert!(mixed.busy());
        // MDM's own work isn't the API's: a look where the API's time didn't grow adds nothing.
        let mut paused = FirstFrameWatch::default();
        paused.look(s(3), Some(1.0));
        paused.look(s(3), Some(1.0));
        assert_eq!(paused.weighed(), s(3) / 6);
        // Mostly idle with a saturated moment: a late first frame is the API's.
        let mut moment = FirstFrameWatch::default();
        moment.look(s(2), Some(1.0));
        moment.look(s(12), Some(0.1));
        assert!(moment.late() && !moment.busy());
    }

    /// The crash report's words for a failure: when, on what, and when it is tried again.
    #[test]
    fn a_failure_says_when_and_when_again() {
        // 2025-11-14 00:00 UTC.
        let t0 = 1_763_078_400;
        let f = Failure {
            details: "Direct3D 12 drew no first frame within 10 s (11 s after start)".into(),
            adapter: Some("NVIDIA GeForce RTX 4060 Laptop GPU".into()),
            driver: Some("32.0.15.6224".into()),
            ..failed(Why::NoFirstFrame, t0, 1)
        };
        assert_eq!(
            f.said(t0 + 60),
            "Direct3D 12 drew no first frame within 10 s (11 s after start) (on 2025-11-14, \
             NVIDIA GeForce RTX 4060 Laptop GPU, driver 32.0.15.6224; tried again from \
             2025-11-21, or after a driver update)"
        );
        let login = Failure {
            at_login: true,
            drivers: None,
            adapter: None,
            ..f.clone()
        };
        assert!(login.said(t0 + 60).ends_with(
            "(on 2025-11-14, just after the session started; tried again at the next start)"
        ));
        let old = Failure {
            why: Why::TooOld,
            drivers: None,
            adapter: None,
            tries: 2,
            ..f
        };
        assert!(old.said(t0).ends_with(
            "(on 2025-11-14, 2 starts in a row; tried again when chosen in View → Draw with)"
        ));
    }

    #[cfg(gpu)]
    #[test]
    fn adapters_in_the_systems_order() {
        use eframe::wgpu::DeviceType::*;
        // The main screen's card first; one that can't draw to the window is passed over.
        let l = [(IntegratedGpu, false), (DiscreteGpu, true), (Cpu, true)];
        assert_eq!(choose(&l, Adapters::Hardware, false), Some(1));
        assert_eq!(choose(&l, Adapters::Software, false), Some(2));
        assert_eq!(choose(&l, Adapters::Any, false), Some(1));
        // No card: a software renderer only when allowed.
        let warp = [(Cpu, true)];
        assert_eq!(choose(&warp, Adapters::Hardware, false), None);
        assert_eq!(choose(&warp, Adapters::Any, false), Some(0));
        assert_eq!(choose(&l, Adapters::Nothing, false), None);
        // macOS: the built-in card before a separate one, whatever the order; the separate one
        // when it is the only one that fits.
        let mac = [(DiscreteGpu, true), (IntegratedGpu, true)];
        assert_eq!(choose(&mac, Adapters::Hardware, true), Some(1));
        assert_eq!(choose(&mac, Adapters::Hardware, false), Some(0));
        assert_eq!(choose(&l, Adapters::Hardware, true), Some(1));
        assert_eq!(choose(&[(VirtualGpu, true)], Adapters::Any, true), Some(0));
    }

    /// The first frame's clock counts the API's time only: MDM's own work (making the app, its
    /// passes) is left out, so a slow start of MDM's isn't taken for Direct3D failing (#280: 10.7
    /// s from OpenGL's context to the first frame on the reporter's computer, at the 10 s limit).
    // The clock's limit is wgpu's alone (`FIRST_FRAME_WITHIN`): not in a build without it
    // (Windows 7's, the BSDs').
    #[cfg(gpu)]
    #[test]
    fn the_first_frame_clock_leaves_out_mdms_own_work() {
        use std::time::{Duration, Instant};
        let s = |n: u64| Duration::from_secs(n);
        let t0 = Instant::now();
        let mut c = FirstFrameClock::started(t0);
        // The window and the device: 2 s, the API's.
        assert_eq!(c.counted(t0 + s(2)), s(2));
        // The app made in 12 s: not counted, however long.
        c.pause(t0 + s(2));
        assert_eq!(c.counted(t0 + s(14)), s(2));
        c.resume(t0 + s(14));
        // Its first pass, 3 s of MDM's, then 1 s of painting and presenting.
        c.pause(t0 + s(14));
        c.resume(t0 + s(17));
        assert_eq!(c.counted(t0 + s(18)), s(3));
        assert!(c.counted(t0 + s(18)) < FIRST_FRAME_WITHIN);
        // A driver stuck in its first present is still caught: only its time runs.
        assert!(c.counted(t0 + s(25)) >= FIRST_FRAME_WITHIN);
        // Pausing twice, or resuming a running clock, changes nothing.
        let mut d = FirstFrameClock::started(t0);
        d.pause(t0 + s(1));
        d.pause(t0 + s(5));
        d.resume(t0 + s(6));
        d.resume(t0 + s(8));
        assert_eq!(d.counted(t0 + s(9)), s(4));
    }

    /// Why the first way is tried, for the log and the crash reports (#280).
    #[test]
    fn a_plan_says_why() {
        let Some(api) = GPU else {
            assert_eq!(plan(Some(Api::OpenGl), None, NONE).because, Because::Chosen);
            return;
        };
        assert_eq!(plan(None, None, NONE).because, Because::Default);
        assert_eq!(plan(Some(api), None, NONE).because, Because::Chosen);
        assert_eq!(plan(Some(Api::OpenGl), None, NONE).because, Because::Chosen);
        assert_eq!(
            plan(Some(Api::OpenGl), None, k(true, false, false)).because,
            Because::Chosen
        );
        assert_eq!(
            plan(Some(api), None, k(true, false, false)).because,
            Because::FailedBefore
        );
        assert_eq!(
            plan(Some(api), Some("opengl"), k(true, false, false)).because,
            Because::Override
        );
        // The default fails like a choice where the default is the system's API (Windows).
        let failed_default = plan(None, None, k(true, false, false)).because;
        if DEFAULT == api {
            assert_eq!(failed_default, Because::FailedBefore);
        } else {
            assert_eq!(failed_default, Because::Default);
        }
        assert_eq!(
            Because::Chosen.words("Direct3D 12"),
            "chosen in View → Draw with"
        );
        assert!(
            Because::FailedBefore
                .words("Direct3D 12")
                .starts_with("Direct3D 12 failed here before: ")
        );
    }

    /// Every combination of what the data folder can remember.
    fn every_known() -> Vec<Known> {
        (0..32u8)
            .map(|b| Known {
                card_failed: b & 1 != 0,
                software_failed: b & 2 != 0,
                gl_failed: b & 4 != 0,
                llvmpipe: b & 8 != 0,
                llvmpipe_failed: b & 16 != 0,
            })
            .collect()
    }

    /// #2729: nobody's start changes unless Software is chosen or switched on: without it, the
    /// setting's own plan, whatever the data folder remembers.
    #[test]
    fn software_off_is_the_settings_own_plan() {
        for known in every_known() {
            for setting in [None, Some(Api::OpenGl), GPU] {
                for o in [None, Some("opengl"), Some("software")] {
                    assert_eq!(
                        plan_for(setting, Software::Off, o, known),
                        plan(setting, o, known),
                        "{setting:?} {o:?} {known:?}"
                    );
                }
            }
        }
    }

    /// The testing override still comes first.
    #[test]
    fn the_override_beats_software() {
        for s in [Software::Chosen, Software::Switch] {
            assert_eq!(
                plan_for(None, s, Some("opengl"), NONE),
                plan(None, Some("opengl"), NONE)
            );
        }
    }

    /// Windows (64-bit): Software chosen draws with WARP, watched, then OpenGL and any adapter;
    /// Mesa's llvmpipe, once downloaded, before WARP. The switch plans the same, said apart.
    #[cfg(all(windows, gpu, not(target_arch = "x86")))]
    #[test]
    fn windows_software_draws_with_llvmpipe_then_warp() {
        let (soft, gl, any) = (
            Attempt::Gpu(Adapters::Software),
            Attempt::OpenGl,
            Attempt::Gpu(Adapters::Any),
        );
        for setting in [None, Some(Api::OpenGl), Some(Api::Direct3D)] {
            let p = plan_for(setting, Software::Chosen, None, NONE);
            assert_eq!(p.attempts, vec![soft, gl, any], "{setting:?}");
            assert_eq!(p.watch, vec![soft]);
            assert_eq!(p.because, Because::Software);
            assert!(p.gl_checked);
        }
        let mesa = Known {
            llvmpipe: true,
            ..NONE
        };
        let p = plan_for(None, Software::Switch, None, mesa);
        assert_eq!(p.attempts, vec![Attempt::Llvmpipe, soft, gl, any]);
        assert_eq!(p.watch, vec![Attempt::Llvmpipe, soft]);
        assert_eq!(p.because, Because::SoftwareSwitch);
        // llvmpipe failed here: WARP alone; WARP failed too: the setting's plan, which says why.
        let p = plan_for(
            None,
            Software::Chosen,
            None,
            Known {
                llvmpipe_failed: true,
                ..mesa
            },
        );
        assert_eq!(p.attempts, vec![soft, gl, any]);
        let both = Known {
            software_failed: true,
            llvmpipe_failed: true,
            ..mesa
        };
        let p = plan_for(None, Software::Chosen, None, both);
        assert_eq!(p.attempts, plan(None, None, both).attempts);
        assert_eq!(p.because, Because::SoftwareFailed);
        assert!(
            Because::SoftwareFailed
                .words("Direct3D 12")
                .starts_with("software drawing failed here before")
        );
    }

    /// Linux: Software is Vulkan on Mesa's lavapipe (llvmpipe's Vulkan driver), watched, then
    /// OpenGL and Vulkan on any adapter.
    #[cfg(all(target_os = "linux", gpu))]
    #[test]
    fn linux_software_draws_with_lavapipe() {
        let p = plan_for(Some(Api::OpenGl), Software::Chosen, None, NONE);
        assert_eq!(
            p.attempts,
            vec![
                Attempt::Gpu(Adapters::Software),
                Attempt::OpenGl,
                Attempt::Gpu(Adapters::Any)
            ]
        );
        assert_eq!(p.watch, vec![Attempt::Gpu(Adapters::Software)]);
        let failed = k(false, true, false);
        let p = plan_for(Some(Api::OpenGl), Software::Chosen, None, failed);
        assert_eq!(p.attempts, plan(Some(Api::OpenGl), None, failed).attempts);
        assert_eq!(p.because, Because::SoftwareFailed);
    }

    /// macOS: no software renderer MDM can ask for, so nothing changes (the choice isn't offered).
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_has_no_software_choice() {
        const { assert!(!SOFTWARE_HERE) };
        for known in every_known() {
            assert_eq!(
                plan_for(None, Software::Chosen, None, known),
                plan(None, None, known)
            );
        }
    }

    /// #2729's crash-recovery check: a start whose first way crashes (or never shows its first
    /// frame) every time. A watched way's failure is remembered and the next start passes it
    /// over; an unwatched one isn't, and MDM doesn't start again by itself. So the starts that
    /// move on by themselves end within a few, with Software chosen or switched on, from any
    /// state of the data folder: software drawing that crashes too can't bounce forever.
    #[test]
    fn software_that_crashes_too_cannot_loop() {
        for s in [Software::Off, Software::Chosen, Software::Switch] {
            for setting in [None, Some(Api::OpenGl), GPU] {
                for start in every_known() {
                    let mut known = start;
                    let mut moves = 0;
                    loop {
                        let p = plan_for(setting, s, None, known);
                        let Some(&first) = p.attempts.first() else {
                            break;
                        };
                        if !p.watch.contains(&first) {
                            break;
                        }
                        moves += 1;
                        // Each move remembers a way that wasn't remembered yet: at most one per
                        // way, so the moves end.
                        let flag = match first {
                            Attempt::Llvmpipe => &mut known.llvmpipe_failed,
                            Attempt::Gpu(Adapters::Software) => &mut known.software_failed,
                            Attempt::Gpu(_) => &mut known.card_failed,
                            Attempt::OpenGl => &mut known.gl_failed,
                        };
                        assert!(
                            !*flag && moves <= 4,
                            "{s:?} {setting:?} from {start:?}: {first:?} watched again at move {moves}, {p:?}"
                        );
                        *flag = true;
                    }
                }
            }
        }
    }

    /// `--software-drawing` (or `/software-drawing`) for one start, else the setting.
    #[test]
    fn the_software_drawing_switch() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(software_switch(&args(&["--software-drawing"])));
        assert!(software_switch(&args(&["/Software-Drawing", "/d", "x"])));
        assert!(!software_switch(&args(&["/renderer", "software"])));
        assert_eq!(software_asked(false, &[]), Software::Off);
        assert_eq!(software_asked(true, &[]), Software::Chosen);
        assert_eq!(
            software_asked(false, &args(&["--software-drawing"])),
            Software::Switch
        );
    }
}
