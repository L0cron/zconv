type TaskState = {
  progress: { current: number; completed: number; tasks?: { status: string }[] } | null;
  outputs: string[];
  running: boolean;
  stopped: boolean;
  conversionError: string;
  paused: boolean;
};

export function taskStatus(index: number, format: string, state: TaskState) {
  if (!format) return "Choose format";
  const { progress, outputs, running, stopped, conversionError, paused } = state;
  if (!progress) return "Queued";
  const task = progress.tasks?.[index];
  if (task) {
    if (task.status === "completed") return "Completed";
    if (task.status === "failed") return "Failed";
    if (task.status === "stopped") return "Stopped";
    if (task.status === "queued") return "Queued";
    if (stopped) return "Stopped";
    if (paused && running) return "Paused";
    return task.status === "preparing" ? "Preparing" : running ? "Converting" : "Queued";
  }
  if (index < Math.max(outputs.length, progress.completed)) return "Completed";
  if (index !== progress.current - 1) return "Queued";
  if (stopped) return "Stopped";
  if (conversionError) return "Failed";
  if (paused && running) return "Paused";
  return running ? "Converting" : "Queued";
}
