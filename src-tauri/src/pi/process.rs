use super::{
    Engine,
    protocol::{Command, Record, redact_record},
};
use serde_json::Value;
use std::{collections::HashMap, io, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Child,
    sync::{broadcast, mpsc, oneshot},
    time::{Instant, timeout},
};

const MAX_FRAME: usize = 8 * 1024 * 1024;
const MAX_REQUESTS: usize = 32;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(35);

type Reply = oneshot::Sender<Result<Value, String>>;

struct Request {
    command: Command,
    reply: Reply,
}

#[derive(Clone)]
pub struct Client {
    requests: mpsc::Sender<Request>,
}

pub struct ExitGuard {
    signal: Option<oneshot::Sender<()>>,
    finished: Option<oneshot::Receiver<()>>,
}

impl ExitGuard {
    pub async fn stop(mut self) {
        let finished = self.finished.take();
        drop(self);
        if let Some(finished) = finished {
            let _ = timeout(Duration::from_secs(3), finished).await;
        }
    }
}

impl Drop for ExitGuard {
    fn drop(&mut self) {
        if let Some(signal) = self.signal.take() {
            let _ = signal.send(());
        }
    }
}

impl Client {
    pub fn start(
        engine: &Engine,
        workspace: &Path,
        extension: &Path,
        writable: bool,
    ) -> Result<(Self, ExitGuard, broadcast::Receiver<Record>), String> {
        let mut command = engine.command();
        let tools = if writable {
            "read,grep,find,ls,edit,write,bash"
        } else {
            "read,grep,find,ls"
        };
        command
            .args([
                "--mode",
                "rpc",
                "--no-extensions",
                "--no-approve",
                "--no-mcp",
                "--offline",
                "--no-skills",
                "--no-prompt-templates",
                "--tools",
                tools,
            ])
            .arg("-e")
            .arg(extension)
            .current_dir(workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Self::spawn(command)
    }

    fn spawn(
        mut command: tokio::process::Command,
    ) -> Result<(Self, ExitGuard, broadcast::Receiver<Record>), String> {
        let mut child = command
            .spawn()
            .map_err(|_| "Could not start Pi in this workspace.")?;
        #[cfg(windows)]
        let job = windows_job::Job::attach(&child)
            .map_err(|_| "Could not start Pi with Windows process cleanup protection.")?;
        let mut stdin = child.stdin.take().ok_or("Pi stdin is unavailable.")?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or("Pi stdout is unavailable.")?);
        let mut stderr = child.stderr.take().ok_or("Pi stderr is unavailable.")?;
        let (send, mut requests) = mpsc::channel::<Request>(MAX_REQUESTS);
        let (events, receive) = broadcast::channel(128);
        let (exit, mut stop) = oneshot::channel();
        let (done, finished) = oneshot::channel();
        let (frames, mut frames_rx) = mpsc::channel(8);

        let read = tokio::spawn(async move {
            loop {
                let frame = read_frame(&mut stdout, MAX_FRAME).await;
                let end = !matches!(frame, Ok(Some(_)));
                if frames.send(frame).await.is_err() || end {
                    break;
                }
            }
        });
        let drain = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
        });

        tokio::spawn(async move {
            #[cfg(windows)]
            let job = job;
            let mut pending: HashMap<u64, (&'static str, Reply, Instant)> = HashMap::new();
            let mut sequence = 0_u64;
            let closed = loop {
                tokio::select! {
                    _ = &mut stop => break "Pi disconnected.",
                    result = child.wait() => break if result.is_ok() { "Pi exited. Reopen the workspace to reconnect." } else { "Pi could not be monitored." },
                    request = requests.recv() => {
                        let Some(Request { command, reply }) = request else { break "Pi disconnected." };
                        if reply.is_closed() { continue; }
                        pending.retain(|_, (_, sender, started)| !sender.is_closed() && started.elapsed() < REQUEST_TIMEOUT);
                        if pending.len() >= MAX_REQUESTS {
                            let _ = reply.send(Err("Pi is busy. Try again shortly.".into()));
                            continue;
                        }
                        sequence += 1;
                        let name = command.name();
                        let expects_reply = command.expects_reply();
                        let bytes = command.encode(sequence);
                        match timeout(Duration::from_secs(3), stdin.write_all(&bytes)).await {
                            Ok(Ok(())) if expects_reply => {
                                pending.insert(sequence, (name, reply, Instant::now()));
                            }
                            Ok(Ok(())) => { let _ = reply.send(Ok(Value::Null)); }
                            _ => {
                                let _ = reply.send(Err("Could not write to Pi.".into()));
                                break "Pi stopped reading requests.";
                            }
                        }
                    }
                    frame = frames_rx.recv() => {
                        let Some(Ok(Some(frame))) = frame else { break "Pi closed its output or returned an oversized message." };
                        let Ok(record) = serde_json::from_slice::<Record>(&frame) else {
                            break "Pi returned malformed RPC data. Reconnect after checking the Pi installation.";
                        };
                        match record {
                            Record::Response { id, command, success, data } => {
                                let Some(id) = id.and_then(|id| id.parse::<u64>().ok()) else { continue };
                                let Some((expected, reply, _)) = pending.remove(&id) else { continue };
                                let result = if command != expected {
                                    Err("Pi returned a mismatched RPC response.".into())
                                } else if success {
                                    Ok(data.unwrap_or(Value::Null))
                                } else {
                                    Err(format!("Pi rejected {expected}. Check the model, provider setup or Pi version."))
                                };
                                let _ = reply.send(result);
                            }
                            Record::Unknown => {}
                            event => {
                                let _ = events.send(redact_record(event));
                            }
                        }
                    }
                }
            };
            for (_, (_, reply, _)) in pending {
                let _ = reply.send(Err(closed.into()));
            }
            let _ = events.send(Record::Disconnected {
                message: closed.into(),
            });
            read.abort();
            drain.abort();
            shutdown(child, stdin).await;
            #[cfg(windows)]
            drop(job);
            let _ = done.send(());
        });
        Ok((
            Self { requests: send },
            ExitGuard {
                signal: Some(exit),
                finished: Some(finished),
            },
            receive,
        ))
    }

    pub async fn request(&self, command: Command) -> Result<Value, String> {
        let (reply, receive) = oneshot::channel();
        self.requests
            .try_send(Request { command, reply })
            .map_err(|failure| {
                match failure {
                    mpsc::error::TrySendError::Full(_) => "Pi is busy. Try again shortly.",
                    mpsc::error::TrySendError::Closed(_) => {
                        "Pi is disconnected. Reopen the workspace."
                    }
                }
                .to_string()
            })?;
        timeout(REQUEST_TIMEOUT, receive)
            .await
            .map_err(|_| "Pi did not answer in time. Reconnect if it remains unresponsive.")?
            .map_err(|_| "Pi disconnected before answering.".to_string())?
    }
}

async fn shutdown(mut child: Child, mut stdin: tokio::process::ChildStdin) {
    let _ = timeout(Duration::from_millis(250), stdin.shutdown()).await;
    drop(stdin);
    if timeout(Duration::from_secs(2), child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
}

pub(super) async fn read_frame(
    reader: &mut (impl AsyncBufRead + Unpin),
    limit: usize,
) -> io::Result<Option<Vec<u8>>> {
    let mut frame = Vec::new();
    loop {
        let bytes = reader.fill_buf().await?;
        if bytes.is_empty() {
            return if frame.is_empty() {
                Ok(None)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            };
        }
        let newline = bytes.iter().position(|b| *b == b'\n');
        let count = newline.map_or(bytes.len(), |index| index + 1);
        if frame.len() + count > limit {
            return Err(io::ErrorKind::InvalidData.into());
        }
        frame.extend_from_slice(&bytes[..count]);
        reader.consume(count);
        if newline.is_some() {
            frame.pop();
            if frame.last() == Some(&b'\r') {
                frame.pop();
            }
            return Ok(Some(frame));
        }
    }
}

#[cfg(windows)]
mod windows_job {
    use std::{
        io,
        mem::{size_of, zeroed},
        ptr,
    };
    use tokio::process::Child;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                SetInformationJobObject,
            },
            Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE},
        },
    };

    pub struct Job(HANDLE);
    // The owned kernel handle can be closed from any thread.
    unsafe impl Send for Job {}

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    impl Job {
        pub fn attach(child: &Child) -> io::Result<Self> {
            let pid = child.id().ok_or(io::ErrorKind::NotFound)?;
            unsafe {
                let handle = CreateJobObjectW(ptr::null(), ptr::null());
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let job = Self(handle);
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    ptr::from_ref(&limits).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) == 0
                {
                    return Err(io::Error::last_os_error());
                }
                let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
                if process.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let result = AssignProcessToJobObject(job.0, process);
                let error = io::Error::last_os_error();
                CloseHandle(process);
                if result == 0 {
                    return Err(error);
                }
                Ok(job)
            }
        }
    }
}
#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;
