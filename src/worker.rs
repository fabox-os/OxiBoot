//! The privileged half of the program. It is started either directly (when the GUI
//! already runs as root) or through `pkexec`, receives one `Job` on stdin and reports
//! `Event`s on stdout as JSON lines. Replaces the Win32 parts of `format.c`, `drive.c`
//! and `badblocks.c`.

use crate::device;
use crate::image;
use crate::job::{Event, FsType, Job, PartScheme, Target};
use anyhow::{anyhow, bail, Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, Read, Seek, SeekFrom, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const BLOCK: usize = 1 << 20;

#[derive(Debug)]
pub struct Cancelled;
impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cancelled")
    }
}
impl std::error::Error for Cancelled {}

pub type Emit<'a> = &'a mut dyn FnMut(Event);

/// Rate-limits progress events to ~10 per second.
struct Throttle(Instant);
impl Throttle {
    fn new() -> Self {
        Throttle(Instant::now() - Duration::from_secs(1))
    }
    fn progress(&mut self, emit: Emit, done: u64, total: u64) {
        if self.0.elapsed() >= Duration::from_millis(100) || done >= total {
            self.0 = Instant::now();
            emit(Event::Progress(done, total));
        }
    }
}

fn check(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(Cancelled.into())
    } else {
        Ok(())
    }
}

// ---------------------------------------------------------------- entry point

pub fn run_stdio() -> i32 {
    let stdin = std::io::stdin();
    let mut lines = std::io::BufReader::new(stdin).lines();
    let out = std::io::stdout();
    let mut emit = |e: Event| {
        let mut o = out.lock();
        let _ = writeln!(o, "{}", serde_json::to_string(&e).unwrap());
        let _ = o.flush();
    };

    let job: Job = match lines.next() {
        Some(Ok(l)) => match serde_json::from_str(&l) {
            Ok(j) => j,
            Err(e) => {
                emit(Event::Failed(format!("bad job: {e}")));
                return 2;
            }
        },
        _ => {
            emit(Event::Failed("no job received".into()));
            return 2;
        }
    };

    let cancel = Arc::new(AtomicBool::new(false));
    {
        let c = cancel.clone();
        std::thread::spawn(move || {
            // Any further line, or the GUI going away (EOF), cancels the job.
            let _ = lines.next();
            c.store(true, Ordering::Relaxed);
        });
    }

    finish(&job, &cancel, &mut emit)
}

/// Runs the job and reports the outcome as the terminal event. Returns the exit code.
fn finish(job: &Job, cancel: &AtomicBool, emit: Emit) -> i32 {
    match run_job(job, cancel, emit) {
        Ok(msg) => {
            emit(Event::Done(msg));
            0
        }
        Err(e) if e.downcast_ref::<Cancelled>().is_some() => {
            emit(Event::Cancelled);
            1
        }
        Err(e) => {
            emit(Event::Failed(format!("{e:#}")));
            1
        }
    }
}

/// File-based worker used for the Windows UAC relaunch (an elevated process cannot be
/// given pipes): the job is read from `job_path`, events are appended to `events_path`
/// as JSON lines, and the job is cancelled as soon as `cancel_path` exists.
pub fn run_files(job_path: &str, events_path: &str, cancel_path: &str) -> i32 {
    let events = std::sync::Mutex::new(OpenOptions::new().create(true).append(true).open(events_path).ok());
    let mut emit = |e: Event| {
        if let Some(f) = events.lock().unwrap().as_mut() {
            let _ = writeln!(f, "{}", serde_json::to_string(&e).unwrap());
            let _ = f.flush();
        }
    };
    let job: Job = match std::fs::read_to_string(job_path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(j) => j,
        Err(e) => {
            emit(Event::Failed(format!("bad job: {e}")));
            return 2;
        }
    };
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let (c, path) = (cancel.clone(), std::path::PathBuf::from(cancel_path));
        std::thread::spawn(move || loop {
            if path.exists() {
                c.store(true, Ordering::Relaxed);
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        });
    }
    finish(&job, &cancel, &mut emit)
}

pub fn run_job(job: &Job, cancel: &AtomicBool, emit: Emit) -> Result<String> {
    let root = crate::runner::is_root();
    let test_file = std::env::var_os("OXIBOOT_TEST_ALLOW_FILE").is_some();
    let dev_of = |p: &str| -> Result<()> {
        if test_file && std::path::Path::new(p).is_file() {
            return Ok(());
        }
        if !root {
            bail!("the worker must run as root");
        }
        device::validate_target(p).map_err(|e| anyhow!(e))?;
        Ok(())
    };
    match job {
        Job::WriteImage { device, image, verify, eject } => {
            dev_of(device)?;
            let msg = write_image(device, image, *verify, cancel, emit)?;
            if *eject {
                eject_device(device, emit);
            }
            Ok(msg)
        }
        Job::Format { device, scheme, fs, label, quick, target, cluster } => {
            dev_of(device)?;
            format_device(device, *scheme, *fs, label, *quick, *target, *cluster, cancel, emit)
        }
        Job::BadBlocks { device, passes } => {
            dev_of(device)?;
            bad_blocks(device, *passes, cancel, emit)
        }
    }
}

// ------------------------------------------------------------------ helpers

fn run_cmd(emit: Emit, prog: &str, args: &[&str], stdin: Option<&str>) -> Result<()> {
    emit(Event::Log(format!("$ {} {}", prog, args.join(" "))));
    let mut cmd = Command::new(prog);
    cmd.args(args).stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow!("`{prog}` is not installed (install the package that provides it)")
        } else {
            anyhow!("cannot run {prog}: {e}")
        }
    })?;
    if let Some(s) = stdin {
        child.stdin.take().unwrap().write_all(s.as_bytes())?;
    }
    let o = child.wait_with_output()?;
    for l in String::from_utf8_lossy(&o.stdout).lines().chain(String::from_utf8_lossy(&o.stderr).lines()) {
        if !l.trim().is_empty() {
            emit(Event::Log(l.to_string()));
        }
    }
    if !o.status.success() {
        bail!("`{prog}` failed with {}", o.status);
    }
    Ok(())
}

#[cfg(unix)]
fn is_block(path: &str) -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::fs::metadata(path).map(|m| m.file_type().is_block_device()).unwrap_or(false)
}

#[cfg(windows)]
fn is_block(path: &str) -> bool {
    crate::device_win::physical_number(path).is_some()
}

/// Size of an opened device or file. Windows physical drives cannot be sized by seeking.
#[cfg(not(any(windows, target_os = "macos")))]
fn device_size(f: &mut File, _dev: &str) -> Result<u64> {
    Ok(f.seek(SeekFrom::End(0))?)
}

/// macOS raw disks report their size through ioctls (block size x block count).
#[cfg(target_os = "macos")]
fn device_size(f: &mut File, dev: &str) -> Result<u64> {
    use std::os::fd::AsRawFd;
    const DKIOCGETBLOCKSIZE: libc::c_ulong = 0x4004_6418;
    const DKIOCGETBLOCKCOUNT: libc::c_ulong = 0x4008_6419;
    if !is_block(dev) {
        return Ok(f.seek(SeekFrom::End(0))?);
    }
    let (mut bs, mut bc) = (0u32, 0u64);
    // SAFETY: valid fd; both requests write one integer of the documented size.
    let ok = unsafe {
        libc::ioctl(f.as_raw_fd(), DKIOCGETBLOCKSIZE, &mut bs as *mut u32) == 0
            && libc::ioctl(f.as_raw_fd(), DKIOCGETBLOCKCOUNT, &mut bc as *mut u64) == 0
    };
    if !ok || bs == 0 || bc == 0 {
        bail!("cannot determine the size of {dev}");
    }
    Ok(bs as u64 * bc)
}

#[cfg(windows)]
fn device_size(f: &mut File, dev: &str) -> Result<u64> {
    if is_block(dev) {
        return device::enumerate(true)
            .into_iter()
            .find(|d| d.path == dev)
            .map(|d| d.size)
            .ok_or_else(|| anyhow!("cannot determine the size of {dev}"));
    }
    Ok(f.seek(SeekFrom::End(0))?)
}

/// Opens a device or image file. On Windows the share flags let other handles coexist.
fn open_dev(dev: &str, read: bool, write: bool) -> std::io::Result<File> {
    // macOS: the raw character device (/dev/rdiskN) is much faster than the buffered /dev/diskN.
    #[cfg(target_os = "macos")]
    let dev = &mac_raw_path(dev);
    let mut o = OpenOptions::new();
    o.read(read).write(write);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(3); // FILE_SHARE_READ | FILE_SHARE_WRITE
    }
    o.open(dev)
}

/// `/dev/diskN` -> `/dev/rdiskN`; anything else is returned unchanged.
pub fn mac_raw_path(dev: &str) -> String {
    match dev.strip_prefix("/dev/disk") {
        Some(rest) if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) => format!("/dev/rdisk{rest}"),
        _ => dev.to_string(),
    }
}

/// Raw disk I/O on Windows and macOS must be sector aligned: round the last chunk up (never past the end).
fn padded_len(n: usize, pos: u64, size: u64, block_dev: bool) -> usize {
    if cfg!(any(windows, target_os = "macos")) && block_dev {
        let up = (n + 4095) & !4095;
        up.min((size - pos) as usize).max(n)
    } else {
        n
    }
}

#[cfg(windows)]
fn ps(emit: Emit, script: &str) -> Result<()> {
    run_cmd(emit, "powershell.exe", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script], None)
}

#[cfg(target_os = "linux")]
fn unmount_all(dev: &str, emit: Emit) -> Result<()> {
    if !is_block(dev) {
        return Ok(());
    }
    let name = dev.trim_start_matches("/dev/");
    let mi = device::parse_mountinfo(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default());
    for mp in device::mounts_of(name, &mi) {
        emit(Event::Log(format!("Unmounting {mp}")));
        run_cmd(emit, "umount", &["--", &mp], None)?;
    }
    Ok(())
}

/// Windows refuses raw writes to a disk whose volumes are mounted, so the disk is cleared
/// (partitions removed) first. It is about to be overwritten anyway.
#[cfg(windows)]
fn unmount_all(dev: &str, emit: Emit) -> Result<()> {
    let Some(n) = crate::device_win::physical_number(dev) else { return Ok(()) };
    emit(Event::Status("Preparing the disk".into()));
    ps(
        emit,
        &format!(
            "$ErrorActionPreference='SilentlyContinue'; Set-Disk -Number {n} -IsOffline $false; \
             Set-Disk -Number {n} -IsReadOnly $false; \
             Clear-Disk -Number {n} -RemoveData -RemoveOEM -Confirm:$false; Update-Disk -Number {n}"
        ),
    )
}

/// macOS: unmount every volume of the disk (forced, the disk is about to be overwritten).
#[cfg(target_os = "macos")]
fn unmount_all(dev: &str, emit: Emit) -> Result<()> {
    if !is_block(dev) {
        return Ok(());
    }
    run_cmd(emit, "/usr/sbin/diskutil", &["unmountDisk", "force", dev], None)
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn unmount_all(_dev: &str, _emit: Emit) -> Result<()> {
    Ok(())
}

#[cfg(target_os = "linux")]
fn reread_partitions(dev: &str, emit: Emit) {
    if is_block(dev) {
        let _ = run_cmd(emit, "blockdev", &["--rereadpt", dev], None);
        let _ = run_cmd(emit, "udevadm", &["settle", "--timeout=10"], None);
    }
}

#[cfg(windows)]
fn reread_partitions(dev: &str, emit: Emit) {
    if let Some(n) = crate::device_win::physical_number(dev) {
        let _ = ps(emit, &format!("Update-Disk -Number {n}"));
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn reread_partitions(_dev: &str, _emit: Emit) {}

#[cfg(target_os = "linux")]
fn flush_cache(f: &File) {
    use std::os::fd::AsRawFd;
    // BLKFLSBUF: drop cached pages so read-back really hits the medium.
    // SAFETY: valid fd, ioctl takes no argument.
    unsafe {
        libc::ioctl(f.as_raw_fd(), 0x1261);
        libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
    }
}

#[cfg(not(target_os = "linux"))]
fn flush_cache(_f: &File) {}

/// Zero the final `n` bytes so an old backup GPT cannot resurrect.
fn zero_tail(f: &mut File, size: u64, n: u64) -> Result<()> {
    let n = n.min(size);
    f.seek(SeekFrom::Start(size - n))?;
    f.write_all(&vec![0u8; n as usize])?;
    Ok(())
}

// ---------------------------------------------------------------- write image

pub fn write_image(dev: &str, img: &str, verify: bool, cancel: &AtomicBool, emit: Emit) -> Result<String> {
    let info = image::inspect(img).with_context(|| format!("cannot read {img}"))?;
    emit(Event::Log(format!(
        "Image: {} ({}, compression: {})",
        img,
        device::human_size(info.file_size),
        info.compression.name()
    )));
    unmount_all(dev, emit)?;

    let mut out = open_dev(dev, false, true).with_context(|| format!("cannot open {dev}"))?;
    let size = device_size(&mut out, dev)?;
    let blk = is_block(dev);
    if info.compression == image::Compression::None && info.file_size > size {
        bail!("image ({}) is larger than the device ({})", device::human_size(info.file_size), device::human_size(size));
    }
    out.seek(SeekFrom::Start(0))?;
    if is_block(dev) && size > (4 << 20) {
        emit(Event::Status("Clearing old partition tables".into()));
        zero_tail(&mut out, size, 1 << 20)?;
        out.seek(SeekFrom::Start(0))?;
    }

    emit(Event::Status("Writing image".into()));
    let (mut reader, counter) = image::open_reader(img)?;
    let mut buf = vec![0u8; BLOCK];
    let mut written = 0u64;
    let mut th = Throttle::new();
    loop {
        check(cancel)?;
        let n = read_full(&mut reader, &mut buf)?;
        if n == 0 {
            break;
        }
        if written + n as u64 > size {
            bail!("image does not fit on the device ({})", device::human_size(size));
        }
        let wn = padded_len(n, written, size, blk);
        buf[n..wn].fill(0);
        out.write_all(&buf[..wn])?;
        written += n as u64;
        th.progress(emit, counter.load(Ordering::Relaxed).min(info.file_size), info.file_size);
    }
    emit(Event::Status("Flushing to device".into()));
    out.sync_all()?;
    emit(Event::Log(format!("Wrote {}", device::human_size(written))));

    if verify {
        emit(Event::Status("Verifying".into()));
        flush_cache(&out);
        drop(out);
        let mut dev_r = open_dev(dev, true, false).with_context(|| format!("cannot open {dev}"))?;
        let (mut reader, _) = image::open_reader(img)?;
        let (mut a, mut b) = (vec![0u8; BLOCK], vec![0u8; BLOCK]);
        let mut pos = 0u64;
        let mut th = Throttle::new();
        loop {
            check(cancel)?;
            let n = read_full(&mut reader, &mut a)?;
            if n == 0 {
                break;
            }
            let rn = padded_len(n, pos, size, blk);
            dev_r.read_exact(&mut b[..rn])?;
            if a[..n] != b[..n] {
                let off = a[..n].iter().zip(&b[..n]).position(|(x, y)| x != y).unwrap_or(0) as u64;
                bail!("verification failed at byte offset {}", pos + off);
            }
            pos += n as u64;
            th.progress(emit, pos, written);
        }
        emit(Event::Log("Verification passed".into()));
    } else {
        drop(out);
    }
    reread_partitions(dev, emit);
    Ok(format!("Image written ({})", device::human_size(written)))
}

fn read_full(r: &mut dyn Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        let n = r.read(&mut buf[got..])?;
        if n == 0 {
            break;
        }
        got += n;
    }
    Ok(got)
}

// --------------------------------------------------------------------- format

pub fn sanitize_label(fs: FsType, label: &str) -> String {
    match fs {
        FsType::Fat32 => label
            .to_uppercase()
            .chars()
            .filter(|c| !"\"*+,./:;<=>?[\\]|".contains(*c) && !c.is_control())
            .take(11)
            .collect::<String>()
            .trim_end()
            .to_string(),
        FsType::ExFat => label.chars().filter(|c| !c.is_control()).take(15).collect(),
        FsType::Ntfs => label.chars().filter(|c| !c.is_control()).take(32).collect(),
        FsType::Ext2 | FsType::Ext3 | FsType::Ext4 | FsType::Btrfs => {
            label.chars().filter(|c| !c.is_control()).take(16).collect()
        }
    }
}

/// sfdisk input describing one partition. `target` decides the boot flags:
/// MBR gets the active flag for BIOS, GPT gets the EFI System type for UEFI FAT volumes.
pub fn sfdisk_script(scheme: PartScheme, fs: FsType, target: Target) -> String {
    match scheme {
        PartScheme::Mbr => {
            let t = match fs {
                FsType::Fat32 => "c",
                FsType::ExFat | FsType::Ntfs => "7",
                _ => "83",
            };
            let boot = if target.has_bios() { ", bootable" } else { "" };
            format!("label: dos\nstart=1MiB, type={t}{boot}\n")
        }
        PartScheme::Gpt => {
            let t = match fs {
                FsType::Fat32 if target.has_uefi() => "C12A7328-F81F-11D2-BA4B-00A0C93EC93B",
                FsType::Fat32 | FsType::ExFat | FsType::Ntfs => "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7",
                _ => "0FC63DAF-8483-4772-8E79-3D69D8477DE4",
            };
            format!("label: gpt\nstart=1MiB, type={t}\n")
        }
    }
}

/// Cluster sizes (bytes) offered for a file system; 0 means the tool default.
pub fn cluster_choices(fs: FsType) -> &'static [u32] {
    match fs {
        FsType::Fat32 => &[0, 512, 1024, 2048, 4096, 8192, 16384, 32768],
        FsType::ExFat => &[0, 4096, 8192, 16384, 32768, 65536, 131072],
        FsType::Ntfs => &[0, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536],
        FsType::Ext2 | FsType::Ext3 | FsType::Ext4 => &[0, 1024, 2048, 4096],
        FsType::Btrfs => &[0],
    }
}

/// Command line for creating `fs` on `part`. Returns an error for unsupported cluster sizes.
pub fn mkfs_command(fs: FsType, label: &str, cluster: u32, part: &str) -> Result<(String, Vec<String>)> {
    if !cluster_choices(fs).contains(&cluster) {
        bail!("cluster size {} is not valid for {}", cluster, fs.name());
    }
    let mut a: Vec<String> = Vec::new();
    let prog = match fs {
        FsType::Fat32 => {
            a.extend(["-F".into(), "32".into()]);
            if cluster > 0 {
                // mkfs.fat takes sectors per cluster (512-byte sectors)
                a.extend(["-s".into(), (cluster / 512).to_string()]);
            }
            if !label.is_empty() {
                a.extend(["-n".into(), label.into()]);
            }
            "mkfs.fat"
        }
        FsType::ExFat => {
            if cluster > 0 {
                a.extend(["-c".into(), cluster.to_string()]);
            }
            if !label.is_empty() {
                a.extend(["-L".into(), label.into()]);
            }
            "mkfs.exfat"
        }
        FsType::Ntfs => {
            a.push("-f".into());
            if cluster > 0 {
                a.extend(["-c".into(), cluster.to_string()]);
            }
            if !label.is_empty() {
                a.extend(["-L".into(), label.into()]);
            }
            "mkfs.ntfs"
        }
        FsType::Ext2 | FsType::Ext3 | FsType::Ext4 => {
            a.push("-F".into());
            if cluster > 0 {
                a.extend(["-b".into(), cluster.to_string()]);
            }
            if !label.is_empty() {
                a.extend(["-L".into(), label.into()]);
            }
            match fs {
                FsType::Ext2 => "mkfs.ext2",
                FsType::Ext3 => "mkfs.ext3",
                _ => "mkfs.ext4",
            }
        }
        FsType::Btrfs => {
            a.push("-f".into());
            if !label.is_empty() {
                a.extend(["-L".into(), label.into()]);
            }
            "mkfs.btrfs"
        }
    };
    a.push(part.into());
    Ok((prog.to_string(), a))
}

/// Power the drive off after writing (safe removal). Best effort: failure is logged only.
#[cfg(target_os = "linux")]
pub fn eject_device(dev: &str, emit: Emit) {
    if is_block(dev) {
        match run_cmd(emit, "udisksctl", &["power-off", "-b", dev], None) {
            Ok(()) => emit(Event::Log("Drive can now be safely removed".into())),
            Err(e) => emit(Event::Log(format!("Could not eject: {e}"))),
        }
    }
}

#[cfg(target_os = "macos")]
pub fn eject_device(dev: &str, emit: Emit) {
    match run_cmd(emit, "/usr/sbin/diskutil", &["eject", dev], None) {
        Ok(()) => emit(Event::Log("Drive can now be safely removed".into())),
        Err(e) => emit(Event::Log(format!("Could not eject: {e}"))),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn eject_device(_dev: &str, emit: Emit) {
    emit(Event::Log("Use the system's safe-removal option before unplugging the drive".into()));
}

pub fn partition_node(dev: &str) -> String {
    if dev.chars().last().is_some_and(|c| c.is_ascii_digit()) {
        format!("{dev}p1")
    } else {
        format!("{dev}1")
    }
}

#[cfg(target_os = "linux")]
pub fn format_device(
    dev: &str,
    scheme: PartScheme,
    fs: FsType,
    label: &str,
    quick: bool,
    target: Target,
    cluster: u32,
    cancel: &AtomicBool,
    emit: Emit,
) -> Result<String> {
    unmount_all(dev, emit)?;
    emit(Event::Status("Creating partition table".into()));
    run_cmd(emit, "wipefs", &["--all", "--force", dev], None)?;
    check(cancel)?;
    run_cmd(emit, "sfdisk", &["--wipe", "always", "--wipe-partitions", "always", dev], Some(&sfdisk_script(scheme, fs, target)))?;
    let _ = run_cmd(emit, "udevadm", &["settle", "--timeout=10"], None);
    let part = partition_node(dev);
    for _ in 0..50 {
        if std::path::Path::new(&part).exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !std::path::Path::new(&part).exists() {
        bail!("partition node {part} did not appear");
    }
    unmount_all(dev, emit)?; // desktop auto-mounters may have raced us

    if !quick {
        emit(Event::Status("Zeroing partition".into()));
        let mut f = OpenOptions::new().write(true).open(&part)?;
        let size = device_size(&mut f, &part)?;
        f.seek(SeekFrom::Start(0))?;
        let z = vec![0u8; BLOCK];
        let (mut pos, mut th) = (0u64, Throttle::new());
        while pos < size {
            check(cancel)?;
            let n = ((size - pos) as usize).min(BLOCK);
            f.write_all(&z[..n])?;
            pos += n as u64;
            th.progress(emit, pos, size);
        }
        f.sync_all()?;
    }
    check(cancel)?;

    emit(Event::Status("Creating file system".into()));
    let l = sanitize_label(fs, label);
    let (prog, args) = mkfs_command(fs, &l, cluster, &part)?;
    let args: Vec<&str> = args.iter().map(|x| x.as_str()).collect();
    run_cmd(emit, &prog, &args, None)?;
    reread_partitions(dev, emit);
    Ok(format!("Formatted {} as {}", dev, fs.name()))
}

/// PowerShell that partitions and formats a whole disk (Windows).
pub fn windows_format_script(
    n: u32,
    scheme: PartScheme,
    fs: FsType,
    label: &str,
    quick: bool,
    target: Target,
    cluster: u32,
) -> Result<String> {
    let fsname = match fs {
        FsType::Fat32 => "FAT32",
        FsType::ExFat => "exFAT",
        FsType::Ntfs => "NTFS",
        other => bail!("{} cannot be created on Windows (use FAT32, exFAT or NTFS)", other.name()),
    };
    if !cluster_choices(fs).contains(&cluster) {
        bail!("cluster size {} is not valid for {}", cluster, fs.name());
    }
    let style = if scheme == PartScheme::Gpt { "GPT" } else { "MBR" };
    let active = if scheme == PartScheme::Mbr && target.has_bios() { " -IsActive" } else { "" };
    let label = sanitize_label(fs, label).replace('\'', "''");
    let unit = if cluster > 0 { format!(" -AllocationUnitSize {cluster}") } else { String::new() };
    let full = if quick { "" } else { " -Full" };
    Ok(format!(
        "$ErrorActionPreference='Stop'; \
         Set-Disk -Number {n} -IsOffline $false -ErrorAction SilentlyContinue; \
         Set-Disk -Number {n} -IsReadOnly $false -ErrorAction SilentlyContinue; \
         Clear-Disk -Number {n} -RemoveData -RemoveOEM -Confirm:$false -ErrorAction SilentlyContinue; \
         Initialize-Disk -Number {n} -PartitionStyle {style}; \
         $p = New-Partition -DiskNumber {n} -UseMaximumSize -AssignDriveLetter{active}; \
         Format-Volume -Partition $p -FileSystem {fsname} -NewFileSystemLabel '{label}'{unit}{full} -Confirm:$false -Force | Out-Null"
    ))
}

#[cfg(windows)]
pub fn format_device(
    dev: &str,
    scheme: PartScheme,
    fs: FsType,
    label: &str,
    quick: bool,
    target: Target,
    cluster: u32,
    cancel: &AtomicBool,
    emit: Emit,
) -> Result<String> {
    let n = crate::device_win::physical_number(dev).ok_or_else(|| anyhow!("invalid device {dev}"))?;
    let script = windows_format_script(n, scheme, fs, label, quick, target, cluster)?;
    check(cancel)?;
    emit(Event::Status("Creating file system".into()));
    ps(emit, &script)?;
    Ok(format!("Formatted {} as {}", dev, fs.name()))
}

/// Arguments for `diskutil eraseDisk` (macOS). Only FAT32 and exFAT can be created.
pub fn mac_format_args(scheme: PartScheme, fs: FsType, label: &str, cluster: u32, dev: &str) -> Result<Vec<String>> {
    let fsname = match fs {
        FsType::Fat32 => "FAT32",
        FsType::ExFat => "ExFAT",
        other => bail!("{} cannot be created on macOS (use FAT32 or exFAT)", other.name()),
    };
    if cluster != 0 {
        bail!("a custom cluster size is not supported on macOS");
    }
    let name = sanitize_label(fs, label);
    let name = if name.is_empty() { "UNTITLED".to_string() } else { name };
    let table = if scheme == PartScheme::Gpt { "GPTFormat" } else { "MBRFormat" };
    Ok(vec!["eraseDisk".into(), fsname.into(), name, table.into(), dev.into()])
}

#[cfg(target_os = "macos")]
pub fn format_device(
    dev: &str,
    scheme: PartScheme,
    fs: FsType,
    label: &str,
    _quick: bool,
    _target: Target,
    cluster: u32,
    cancel: &AtomicBool,
    emit: Emit,
) -> Result<String> {
    let args = mac_format_args(scheme, fs, label, cluster, dev)?;
    check(cancel)?;
    emit(Event::Status("Creating file system".into()));
    let args: Vec<&str> = args.iter().map(|a| a.as_str()).collect();
    run_cmd(emit, "/usr/sbin/diskutil", &args, None)?;
    Ok(format!("Formatted {} as {}", dev, fs.name()))
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub fn format_device(
    _dev: &str,
    _scheme: PartScheme,
    _fs: FsType,
    _label: &str,
    _quick: bool,
    _target: Target,
    _cluster: u32,
    _cancel: &AtomicBool,
    _emit: Emit,
) -> Result<String> {
    bail!("formatting is not supported on this system yet")
}

// ----------------------------------------------------------------- bad blocks

const PATTERNS: [u8; 4] = [0xAA, 0x55, 0xFF, 0x00];

pub fn bad_blocks(dev: &str, passes: u32, cancel: &AtomicBool, emit: Emit) -> Result<String> {
    unmount_all(dev, emit)?;
    let mut f = open_dev(dev, true, true).with_context(|| format!("cannot open {dev}"))?;
    let size = device_size(&mut f, dev)?;
    let passes = passes.clamp(1, 4) as usize;
    let total = size * passes as u64 * 2;
    let mut done = 0u64;
    let mut th = Throttle::new();
    let mut bad = 0u64;
    let mut first_bad: Option<u64> = None;
    let (mut w, mut r) = (vec![0u8; BLOCK], vec![0u8; BLOCK]);

    for (pi, &pat) in PATTERNS.iter().take(passes).enumerate() {
        w.fill(pat);
        emit(Event::Status(format!("Pass {}/{}: writing 0x{:02X}", pi + 1, passes, pat)));
        f.seek(SeekFrom::Start(0))?;
        let mut pos = 0u64;
        while pos < size {
            check(cancel)?;
            let n = ((size - pos) as usize).min(BLOCK);
            f.write_all(&w[..n])?;
            pos += n as u64;
            done += n as u64;
            th.progress(emit, done, total);
        }
        f.sync_all()?;
        flush_cache(&f);
        emit(Event::Status(format!("Pass {}/{}: verifying 0x{:02X}", pi + 1, passes, pat)));
        f.seek(SeekFrom::Start(0))?;
        pos = 0;
        while pos < size {
            check(cancel)?;
            let n = ((size - pos) as usize).min(BLOCK);
            f.read_exact(&mut r[..n])?;
            if r[..n] != w[..n] {
                bad += 1;
                if first_bad.is_none() {
                    first_bad = Some(pos);
                }
                if bad <= 20 {
                    emit(Event::Log(format!("Mismatch in block at offset {pos}")));
                }
            }
            pos += n as u64;
            done += n as u64;
            th.progress(emit, done, total);
        }
    }
    if bad > 0 {
        bail!(
            "{} bad block(s) of 1 MiB found (first at offset {}). The drive is faulty or counterfeit.",
            bad,
            first_bad.unwrap_or(0)
        );
    }
    Ok(format!("No errors found in {passes} pass(es)"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn collect() -> (Vec<Event>, impl FnMut(Event)) {
        let v = Vec::new();
        (v, |_e: Event| {})
    }

    #[test]
    fn labels_are_sanitised() {
        assert_eq!(sanitize_label(FsType::Fat32, "my usb:disk long name"), "MY USBDISK");
        assert!(sanitize_label(FsType::Fat32, "abcdefghijklmnop").len() <= 11);
        assert_eq!(sanitize_label(FsType::Ext4, "0123456789abcdefXYZ").len(), 16);
    }

    #[test]
    fn windows_format_script_maps_options() {
        let s = windows_format_script(3, PartScheme::Mbr, FsType::Fat32, "my 'usb'", true, Target::BiosUefi, 0).unwrap();
        assert!(s.contains("-Number 3") && s.contains("-PartitionStyle MBR") && s.contains("-IsActive"));
        assert!(s.contains("-FileSystem FAT32") && s.contains("MY ''USB''") && !s.contains("-Full"));
        let g = windows_format_script(1, PartScheme::Gpt, FsType::Ntfs, "", false, Target::Uefi, 4096).unwrap();
        assert!(g.contains("-PartitionStyle GPT") && !g.contains("-IsActive"));
        assert!(g.contains("-AllocationUnitSize 4096") && g.contains(" -Full"));
        assert!(windows_format_script(1, PartScheme::Gpt, FsType::Ext4, "", true, Target::Uefi, 0).is_err());
        assert!(windows_format_script(1, PartScheme::Gpt, FsType::Fat32, "", true, Target::Uefi, 999).is_err());
    }

    #[test]
    fn mac_raw_paths_and_format_args() {
        assert_eq!(mac_raw_path("/dev/disk4"), "/dev/rdisk4");
        assert_eq!(mac_raw_path("/dev/disk4s1"), "/dev/disk4s1");
        assert_eq!(mac_raw_path("/tmp/file.img"), "/tmp/file.img");
        let a = mac_format_args(PartScheme::Mbr, FsType::Fat32, "my usb", 0, "/dev/disk4").unwrap();
        assert_eq!(a, ["eraseDisk", "FAT32", "MY USB", "MBRFormat", "/dev/disk4"]);
        let g = mac_format_args(PartScheme::Gpt, FsType::ExFat, "", 0, "/dev/disk5").unwrap();
        assert_eq!(g, ["eraseDisk", "ExFAT", "UNTITLED", "GPTFormat", "/dev/disk5"]);
        assert!(mac_format_args(PartScheme::Gpt, FsType::Ntfs, "", 0, "/dev/disk5").is_err());
        assert!(mac_format_args(PartScheme::Gpt, FsType::Fat32, "", 4096, "/dev/disk5").is_err());
    }

    #[test]
    fn padding_only_applies_to_windows_block_devices() {
        assert_eq!(padded_len(1000, 0, 1 << 20, false), 1000);
        let raw = cfg!(any(windows, target_os = "macos"));
        assert_eq!(padded_len(1000, 0, 1 << 20, true), if raw { 4096 } else { 1000 });
        assert_eq!(padded_len(1000, 0, 2048, true), if raw { 2048 } else { 1000 });
    }

    #[test]
    fn partition_node_naming() {
        assert_eq!(partition_node("/dev/sdb"), "/dev/sdb1");
        assert_eq!(partition_node("/dev/nvme0n1"), "/dev/nvme0n1p1");
        assert_eq!(partition_node("/dev/mmcblk0"), "/dev/mmcblk0p1");
    }

    #[test]
    fn sfdisk_scripts() {
        assert!(sfdisk_script(PartScheme::Mbr, FsType::Fat32, Target::Bios).contains("type=c, bootable"));
        assert!(!sfdisk_script(PartScheme::Mbr, FsType::Fat32, Target::Uefi).contains("bootable"));
        assert!(sfdisk_script(PartScheme::Gpt, FsType::Ext4, Target::Bios).starts_with("label: gpt"));
        assert!(sfdisk_script(PartScheme::Gpt, FsType::Fat32, Target::Uefi).contains("C12A7328"));
    }

    #[test]
    fn mkfs_commands_map_options() {
        let (p, a) = mkfs_command(FsType::Fat32, "USB", 4096, "/dev/x1").unwrap();
        assert_eq!(p, "mkfs.fat");
        assert!(a.windows(2).any(|w| w[0] == "-s" && w[1] == "8"));
        let (p, a) = mkfs_command(FsType::Ext4, "", 0, "/dev/x1").unwrap();
        assert_eq!(p, "mkfs.ext4");
        assert!(!a.contains(&"-b".to_string()));
        assert!(mkfs_command(FsType::Ext4, "", 512, "/dev/x1").is_err());
        assert!(mkfs_command(FsType::Btrfs, "", 4096, "/dev/x1").is_err());
    }

    #[test]
    fn write_and_verify_to_file() {
        let dir = tempfile::tempdir().unwrap();
        let img = dir.path().join("a.img");
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&img, &data).unwrap();
        let tgt = dir.path().join("target.bin");
        std::fs::write(&tgt, vec![0xEEu8; 5_000_000]).unwrap();
        let (_, mut emit) = collect();
        let cancel = AtomicBool::new(false);
        let msg = write_image(tgt.to_str().unwrap(), img.to_str().unwrap(), true, &cancel, &mut emit).unwrap();
        assert!(msg.contains("written"));
        let got = std::fs::read(&tgt).unwrap();
        assert_eq!(&got[..data.len()], &data[..]);
        assert_eq!(got[data.len()], 0xEE); // untouched beyond the image
    }

    #[test]
    fn image_too_large_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let img = dir.path().join("a.img");
        std::fs::write(&img, vec![1u8; 2_000_000]).unwrap();
        let tgt = dir.path().join("t.bin");
        std::fs::write(&tgt, vec![0u8; 1_000_000]).unwrap();
        let (_, mut emit) = collect();
        let r = write_image(tgt.to_str().unwrap(), img.to_str().unwrap(), false, &AtomicBool::new(false), &mut emit);
        assert!(r.is_err());
    }

    #[test]
    fn cancel_aborts_write() {
        let dir = tempfile::tempdir().unwrap();
        let img = dir.path().join("a.img");
        std::fs::write(&img, vec![1u8; 2_000_000]).unwrap();
        let tgt = dir.path().join("t.bin");
        std::fs::write(&tgt, vec![0u8; 3_000_000]).unwrap();
        let (_, mut emit) = collect();
        let e = write_image(tgt.to_str().unwrap(), img.to_str().unwrap(), false, &AtomicBool::new(true), &mut emit).unwrap_err();
        assert!(e.downcast_ref::<Cancelled>().is_some());
    }

    #[test]
    fn bad_blocks_clean_file_passes() {
        let dir = tempfile::tempdir().unwrap();
        let tgt = dir.path().join("t.bin");
        std::fs::write(&tgt, vec![0u8; 3 * BLOCK]).unwrap();
        let (_, mut emit) = collect();
        let r = bad_blocks(tgt.to_str().unwrap(), 2, &AtomicBool::new(false), &mut emit).unwrap();
        assert!(r.contains("No errors"));
    }
}
