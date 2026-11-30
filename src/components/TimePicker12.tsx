/** Hour / minute / AM-PM dropdowns. Value is stored as 24-hour "HH:MM". */
export default function TimePicker12({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const [hStr, mStr] = (value || "00:00").split(":");
  const h24 = Math.min(23, Math.max(0, parseInt(hStr, 10) || 0));
  const minute = Math.min(59, Math.max(0, parseInt(mStr, 10) || 0));
  const pm = h24 >= 12;
  const h12 = h24 % 12 === 0 ? 12 : h24 % 12;

  const emit = (hour12: number, min: number, isPm: boolean) => {
    const h = (hour12 % 12) + (isPm ? 12 : 0);
    onChange(`${String(h).padStart(2, "0")}:${String(min).padStart(2, "0")}`);
  };

  // Keep an unusual saved minute (e.g. 07) selectable alongside the 5-minute steps.
  const minutes = Array.from({ length: 12 }, (_, i) => i * 5);
  if (!minutes.includes(minute)) minutes.push(minute), minutes.sort((a, b) => a - b);

  return (
    <span className="time12">
      <select value={h12} onChange={(e) => emit(Number(e.target.value), minute, pm)}>
        {Array.from({ length: 12 }, (_, i) => i + 1).map((h) => (
          <option key={h} value={h}>{h}</option>
        ))}
      </select>
      <span className="colon">:</span>
      <select value={minute} onChange={(e) => emit(h12, Number(e.target.value), pm)}>
        {minutes.map((m) => (
          <option key={m} value={m}>{String(m).padStart(2, "0")}</option>
        ))}
      </select>
      <select value={pm ? "PM" : "AM"} onChange={(e) => emit(h12, minute, e.target.value === "PM")}>
        <option value="AM">AM</option>
        <option value="PM">PM</option>
      </select>
    </span>
  );
}
