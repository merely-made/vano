// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
//
// Dates from texts, texts of dates, and the functions of Annex B. The local
// time zone is expected to be UTC.

const equal = (what, actual, expected) => {
  if (!Object.is(actual, expected)) {
    throw new Error(`${what}: expected ${String(expected)}, got ${String(actual)}`);
  }
};
const at = Date.UTC;

for (const [text, expected] of [
  // The format of the standard.
  ["2020", at(2020, 0)],
  ["2020-06", at(2020, 5)],
  ["2020-01-02", at(2020, 0, 2)],
  ["2020-01-02T03:04", at(2020, 0, 2, 3, 4)],
  ["2020-01-02T03:04:05", at(2020, 0, 2, 3, 4, 5)],
  ["2020-01-02T03:04:05.6Z", at(2020, 0, 2, 3, 4, 5, 600)],
  ["2020-01-02T03:04:05.6789Z", at(2020, 0, 2, 3, 4, 5, 678)],
  ["2020-01-02T03:04:05.678+01:30", at(2020, 0, 2, 1, 34, 5, 678)],
  ["2020-01-02T24:00:00Z", at(2020, 0, 3)],
  ["+002020-01-01T00:00:00Z", at(2020, 0)],
  ["-000001-01-01T00:00:00Z", -62198755200000],
  ["2020-01-02T24:00:01Z", NaN],
  ["2020-01-02T03:60Z", NaN],
  ["2020-13-01", NaN],
  ["-000000-01-01T00:00:00Z", NaN],
  ["+275760-09-13T00:00:00.000Z", 8.64e15],
  ["+275760-09-13T00:00:00.001Z", NaN],
  // What toString and toUTCString write.
  ["Thu Jan 01 1970 00:00:00 GMT+0000", 0],
  ["Thu Jan 01 1970 00:00:00 GMT+0000 (Coordinated Universal Time)", 0],
  ["Wed Jul 15 2020 12:30:00 GMT-0700 (Pacific Daylight Time)", at(2020, 6, 15, 19, 30)],
  ["Thu, 01 Jan 1970 00:00:00 GMT", 0],
  // Other texts that browsers accept.
  ["Dec 25, 1995", at(1995, 11, 25)],
  ["December 17, 1995 03:24:00", at(1995, 11, 17, 3, 24)],
  ["25 December 1995", at(1995, 11, 25)],
  ["12/25/1995", at(1995, 11, 25)],
  ["12/25/95", at(1995, 11, 25)],
  ["1/2/20", at(2020, 0, 2)],
  ["1995/12/25", at(1995, 11, 25)],
  ["2020-01-02 03:04:05", at(2020, 0, 2, 3, 4, 5)],
  ["2020-1-2", at(2020, 0, 2)],
  ["1/2/2020, 3:04:05 PM", at(2020, 0, 2, 15, 4, 5)],
  ["1/2/2020 12:00 AM", at(2020, 0, 2)],
  ["1/2/2020 12:00 PM", at(2020, 0, 2, 12)],
  ["Sat, 25 Dec 1995 13:30:00 +0430", at(1995, 11, 25, 9)],
  ["Mon, 25 Dec 1995 13:30:00 EST", at(1995, 11, 25, 18, 30)],
  ["Feb 30 2020", at(2020, 2, 1)],
  ["Jan 32 2020", NaN],
  ["hello", NaN],
  ["", NaN],
  ["1/2/2020 25:00", NaN],
  ["13/25/1995", NaN],
]) {
  equal(text, Date.parse(text), expected);
  equal(`new Date("${text}")`, new Date(text).getTime(), expected);
}

// Every date's texts can be read again.
for (const time of [0, 1e12, -1e12, 951782400000, at(9999, 11, 31), at(12345, 5, 6), -62135596800000, -1e14, 8.64e15, -8.64e15]) {
  const date = new Date(time);
  equal("toISOString", Date.parse(date.toISOString()), time);
  equal("toJSON", Date.parse(date.toJSON()), time);
}

for (const [time, iso] of [
  [0, "1970-01-01T00:00:00.000Z"],
  [8.64e15, "+275760-09-13T00:00:00.000Z"],
  [-8.64e15, "-271821-04-20T00:00:00.000Z"],
  [-62198755200000, "-000001-01-01T00:00:00.000Z"],
  [-62167219200000, "0000-01-01T00:00:00.000Z"],
  [253402300800000, "+010000-01-01T00:00:00.000Z"],
]) {
  equal("toISOString", new Date(time).toISOString(), iso);
}

// Texts for people.
const afternoon = new Date(at(2020, 0, 2, 15, 4, 5, 678));
equal("toLocaleString", afternoon.toLocaleString(), "1/2/2020, 3:04:05 PM");
equal("toLocaleDateString", afternoon.toLocaleDateString(), "1/2/2020");
equal("toLocaleTimeString", afternoon.toLocaleTimeString(), "3:04:05 PM");
equal("midnight", new Date(0).toLocaleString(), "1/1/1970, 12:00:00 AM");
equal("noon", new Date(at(2020, 11, 31, 12)).toLocaleString(), "12/31/2020, 12:00:00 PM");
equal("read again", Date.parse(afternoon.toLocaleString()), at(2020, 0, 2, 15, 4, 5));
for (const name of ["toLocaleString", "toLocaleDateString", "toLocaleTimeString", "toString", "toDateString", "toTimeString", "toUTCString"]) {
  equal(name, new Date(NaN)[name](), "Invalid Date");
}

// Annex B.
equal("toGMTString", Date.prototype.toGMTString, Date.prototype.toUTCString);
equal("getYear", new Date(at(1995, 5)).getYear(), 95);
equal("getYear", new Date(at(2020, 5)).getYear(), 120);
equal("getYear", new Date(NaN).getYear(), NaN);
const changed = new Date(at(2020, 5, 6, 7, 8, 9));
equal("setYear", changed.setYear(95), at(1995, 5, 6, 7, 8, 9));
equal("setYear", changed.setYear(2001), at(2001, 5, 6, 7, 8, 9));
equal("setYear", changed.setYear(NaN), NaN);
equal("setYear", changed.setYear(100), at(100, 0));

// Values far outside of the range give NaN.
for (const change of [
  (date) => date.setMonth(1e15),
  (date) => date.setFullYear(1e300),
  (date) => date.setHours(1e300),
  (date) => date.setMilliseconds(Infinity),
  (date) => date.setUTCDate(-1e20),
]) {
  const date = new Date(0);
  equal("far", change(date), NaN);
  equal("far date", date.getTime(), NaN);
}
