use chrono::Local;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub time: String,
    pub id: String,
    pub task: String,
}

pub struct NetworkTaskLog {
    entries: VecDeque<LogEntry>,
    last_refresh: Instant,
    refresh_interval: Duration,
    max_rows: usize,
    cursor: usize,
}

impl NetworkTaskLog {
    pub fn new(max_rows: usize, refresh_ms: u64) -> Self {
        let mut instance = Self {
            entries: VecDeque::with_capacity(max_rows.max(32)),
            last_refresh: Instant::now() - Duration::from_secs(10),
            refresh_interval: Duration::from_millis(refresh_ms.max(250)),
            max_rows: max_rows.max(8),
            cursor: 0,
        };
        // Pre-fill initial rows so LOG panel looks full immediately on startup
        let procs = enumerate_processes_win32();
        let timestamp = Local::now().format("%H:%M:%S").to_string();
        for (pid, name) in procs.iter().take(instance.max_rows) {
            instance.push_entry(LogEntry {
                time: timestamp.clone(),
                id: format!("{:06}", pid),
                task: format!("Service Host: {}", name),
            });
            instance.cursor = instance.cursor.wrapping_add(1);
        }
        instance
    }

    pub fn poll(&mut self) {
        let now = Instant::now();
        if now.duration_since(self.last_refresh) < self.refresh_interval {
            return;
        }
        self.last_refresh = now;

        let timestamp = Local::now().format("%H:%M:%S").to_string();
        let procs = enumerate_processes_win32();
        if !procs.is_empty() {
            let idx = self.cursor % procs.len();
            let (pid, name) = &procs[idx];
            self.push_entry(LogEntry {
                time: timestamp,
                id: format!("{:06}", pid),
                task: format!("Service Host: {}", name),
            });
            self.cursor = self.cursor.wrapping_add(1);
        }
    }

    fn push_entry(&mut self, entry: LogEntry) {
        if self.entries.len() >= self.max_rows {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn entries(&self) -> &VecDeque<LogEntry> {
        &self.entries
    }
}

#[cfg(windows)]
fn enumerate_processes_win32() -> Vec<(u32, String)> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                out.push((entry.th32ProcessID, name));
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

#[cfg(not(windows))]
fn enumerate_processes_win32() -> Vec<(u32, String)> {
    Vec::new()
}
