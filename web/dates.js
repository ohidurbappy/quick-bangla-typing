// Today, and a day as the user may want it in a text.

export function today() {
  const now = new Date();
  return { year: now.getFullYear(), month: now.getMonth() + 1, day: now.getDate() };
}

/** `both` is the Gregorian date alone for days that have no Bangla one. */
export function datesOf(engine, { year, month, day }) {
  const dates = engine.date(year, month, day);
  if (!dates) return null;
  const gregorian = `${dates.gregorian} খ্রিষ্টাব্দ`;
  return { ...dates, both: dates.bangla ? `${dates.bangla} বঙ্গাব্দ, ${gregorian}` : gregorian };
}
