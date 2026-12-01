export default function RadialProgress({ value, spinning }: { value: number | null; spinning: boolean }) {
  const percent = value === null ? 25 : Math.round(Math.min(1, Math.max(0, value)) * 100);

  return (
    <svg
      className={`task-ring${spinning && value === null ? " animate-spin" : ""}`}
      width="20"
      height="20"
      viewBox="0 0 24 24"
      aria-hidden="true"
    >
      <circle className="task-ring-track" cx="12" cy="12" r="9" />
      <circle className="task-ring-fill" cx="12" cy="12" r="9" pathLength="100"
        strokeDasharray="100" strokeDashoffset={100 - percent} transform="rotate(-90 12 12)" />
    </svg>
  );
}
