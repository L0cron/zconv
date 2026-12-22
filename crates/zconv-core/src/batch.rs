use crate::{
    control::ConversionControl,
    conversion::{OUTPUT_FORMATS, convert_with_details, duration_controlled},
    encoding::EncodingOptions,
    output::OutputOptions,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    io,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Deserialize)]
pub struct BatchJob {
    pub path: PathBuf,
    pub format: String,
    pub options: Option<EncodingOptions>,
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum TaskStatus {
    Queued,
    Preparing,
    Running,
    Completed,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskProgress {
    pub status: TaskStatus,
    pub progress: Option<f64>,
    pub output: Option<PathBuf>,
    pub error: Option<String>,
    pub hardware_encoder: Option<&'static str>,
    pub elapsed_ms: Option<u64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchProgress {
    pub current: usize,
    pub total: usize,
    pub completed: usize,
    pub filename: String,
    pub file_progress: Option<f64>,
    pub overall_progress: Option<f64>,
    pub eta_seconds: Option<f64>,
    pub tasks: Vec<TaskProgress>,
}

#[derive(Serialize, Debug)]
pub struct BatchResult {
    pub outputs: Vec<PathBuf>,
    pub stopped: bool,
    pub error: Option<String>,
    pub tasks: Vec<TaskProgress>,
}

#[derive(Default)]
struct EtaEstimator {
    samples: VecDeque<(f64, f64)>,
}
impl EtaEstimator {
    fn update(&mut self, active: f64, processed: f64, remaining: f64) -> Option<f64> {
        if processed <= 0.0 {
            return None;
        }
        self.samples.push_back((active, processed));
        while self.samples.len() > 2 && active - self.samples[1].0 > 15.0 {
            self.samples.pop_front();
        }
        let &(first_time, first_processed) = self.samples.front()?;
        let elapsed = active - first_time;
        let advanced = processed - first_processed;
        (elapsed >= 3.0 && advanced > 0.0).then(|| remaining.max(0.0) * elapsed / advanced)
    }
}

struct State {
    event: BatchProgress,
    eta: EtaEstimator,
    last_emit: Instant,
}

/// Bounded workers share one pause/stop control. Results keep input ordering.
/// A corrupt file does not discard successful work or prevent other jobs.
pub fn convert_batch(
    files: &[BatchJob],
    defaults: &EncodingOptions,
    output: &OutputOptions,
    parallel_jobs: usize,
    control: &ConversionControl,
    progress: impl Fn(BatchProgress) + Sync,
) -> io::Result<BatchResult> {
    defaults.validate()?;
    output.validate()?;
    if files.is_empty() || !(1..=8).contains(&parallel_jobs) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Select files and between 1 and 8 parallel jobs",
        ));
    }
    let total = files.len();
    output.destination.validate(&files[0].format, total)?;
    let filename = |index: usize| {
        files[index]
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let mut initial = BatchProgress {
        current: 1,
        total,
        completed: 0,
        filename: filename(0),
        file_progress: None,
        overall_progress: None,
        eta_seconds: None,
        tasks: vec![
            TaskProgress {
                status: TaskStatus::Queued,
                progress: None,
                output: None,
                error: None,
                hardware_encoder: None,
                elapsed_ms: None,
            };
            total
        ],
    };
    // Validate the entire request before any worker creates output.
    for (index, file) in files.iter().enumerate() {
        let error = if !file.path.is_absolute()
            || !file.path.is_file()
            || !OUTPUT_FORMATS.contains(&file.format.as_str())
        {
            Some(format!("Invalid input or format: {}", file.path.display()))
        } else {
            file.options
                .as_ref()
                .unwrap_or(defaults)
                .validate()
                .err()
                .map(|error| format!("{}: {error}", file.path.display()))
        };
        if let Some(error) = error {
            initial.current = index + 1;
            initial.filename = filename(index);
            initial.tasks[index].status = TaskStatus::Failed;
            initial.tasks[index].error = Some(error.clone());
            progress(initial.clone());
            return Ok(BatchResult {
                outputs: vec![],
                stopped: false,
                error: Some(error),
                tasks: initial.tasks,
            });
        }
    }
    progress(initial.clone());
    let baseline = control.active_time();
    let state = Mutex::new(State {
        event: initial,
        eta: EtaEstimator::default(),
        last_emit: Instant::now(),
    });
    let emit = |index: usize, task: TaskProgress, force: bool| {
        let mut state = state.lock().unwrap();
        state.event.tasks[index] = task;
        state.event.current = index + 1;
        state.event.filename = filename(index);
        state.event.file_progress = state.event.tasks[index].progress;
        state.event.completed = state
            .event
            .tasks
            .iter()
            .filter(|task| task.status == TaskStatus::Completed)
            .count();
        let processed: f64 = state
            .event
            .tasks
            .iter()
            .map(|task| {
                if task.status == TaskStatus::Completed {
                    1.0
                } else {
                    task.progress.unwrap_or(0.0)
                }
            })
            .sum();
        let unknown_duration = state
            .event
            .tasks
            .iter()
            .any(|task| task.status == TaskStatus::Running && task.progress.is_none());
        // Preparing the next file does not invalidate progress from other workers.
        if !unknown_duration && state.event.tasks.iter().any(|task| task.progress.is_some()) {
            state.event.overall_progress = Some(processed / total as f64);
        }
        let previous_eta = state.event.eta_seconds;
        state.event.eta_seconds = if unknown_duration {
            state.eta.samples.clear();
            None
        } else if state.event.completed == total {
            Some(0.0)
        } else {
            state
                .eta
                .update(
                    control.active_time().saturating_sub(baseline).as_secs_f64(),
                    processed,
                    total as f64 - processed,
                )
                .or(previous_eta)
        };
        if force || state.last_emit.elapsed() >= Duration::from_millis(100) {
            state.last_emit = Instant::now();
            progress(state.event.clone());
        }
    };
    let workers = parallel_jobs.min(total);
    let cpu_threads = (thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        / workers)
        .clamp(1, 64) as u16;
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    if control.wait_until_running().is_err() {
                        break;
                    }
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= total {
                        break;
                    }
                    let file = &files[index];
                    let mut task = TaskProgress {
                        status: TaskStatus::Preparing,
                        progress: None,
                        output: None,
                        error: None,
                        hardware_encoder: None,
                        elapsed_ms: None,
                    };
                    emit(index, task.clone(), true);
                    let duration = duration_controlled(&file.path, control).ok().flatten();
                    if control.is_stopped() {
                        task.status = TaskStatus::Stopped;
                        emit(index, task, true);
                        break;
                    }
                    task.status = TaskStatus::Running;
                    task.progress = duration.map(|_| 0.0);
                    emit(index, task.clone(), true);
                    let mut options = file.options.unwrap_or(*defaults);
                    if options.threads.is_none() {
                        options.threads = Some(cpu_threads);
                    }
                    let started = control.active_time();
                    let result = convert_with_details(
                        &file.path,
                        &file.format,
                        control,
                        &options,
                        output,
                        |seconds| {
                            let fraction =
                                duration.map(|duration| (seconds / duration).clamp(0.0, 0.99));
                            task.progress = match (task.progress, fraction) {
                                (Some(old), Some(new)) => Some(old.max(new)),
                                (_, next) => next,
                            };
                            emit(index, task.clone(), false);
                        },
                    );
                    task.elapsed_ms =
                        Some(control.active_time().saturating_sub(started).as_millis() as u64);
                    match result {
                        Ok((output, hardware_encoder)) => {
                            task.hardware_encoder = hardware_encoder;
                            task.status = TaskStatus::Completed;
                            task.progress = Some(1.0);
                            task.output = Some(output);
                        }
                        Err(_) if control.is_stopped() => {
                            task.status = TaskStatus::Stopped;
                        }
                        Err(error) => {
                            task.status = TaskStatus::Failed;
                            task.error = Some(format!("{}: {error}", file.path.display()));
                        }
                    }
                    emit(index, task, true);
                }
            });
        }
    });
    let mut state = state.into_inner().unwrap();
    if control.is_stopped() {
        for task in &mut state.event.tasks {
            if matches!(
                task.status,
                TaskStatus::Queued | TaskStatus::Preparing | TaskStatus::Running
            ) {
                task.status = TaskStatus::Stopped;
            }
        }
    }
    state.event.eta_seconds = None;
    progress(state.event.clone());
    let outputs = state
        .event
        .tasks
        .iter()
        .filter_map(|task| task.output.clone())
        .collect();
    let errors: Vec<_> = state
        .event
        .tasks
        .iter()
        .filter_map(|task| task.error.clone())
        .collect();
    Ok(BatchResult {
        outputs,
        stopped: control.is_stopped(),
        error: (!errors.is_empty()).then(|| errors.join("\n")),
        tasks: state.event.tasks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eta_waits_for_samples_and_ignores_startup_delay() {
        let mut eta = EtaEstimator::default();
        assert_eq!(eta.update(100.0, 0.0, 60.0), None);
        assert_eq!(eta.update(101.0, 1.0, 59.0), None);
        assert_eq!(eta.update(102.0, 2.0, 58.0), None);
        assert_eq!(eta.update(105.0, 5.0, 55.0), Some(55.0));
    }
}
