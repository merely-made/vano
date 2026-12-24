// Copyright (C) 2026 the Nova contributors. This code is governed by the
// Mozilla Public License, v. 2.0.
"use strict";

function assertEq(actual, expected, message) {
  if (!Object.is(actual, expected)) {
    throw new Error(
      `${message}: expected ${String(expected)}, got ${String(actual)}`,
    );
  }
}

function assertThrows(type, run, message) {
  try {
    run();
  } catch (error) {
    if (error instanceof type) return;
    throw new Error(`${message}: expected a ${type.name}, got ${error}`);
  }
  throw new Error(`${message}: expected a ${type.name}`);
}

const {
  Duration,
  Instant,
  Now,
  PlainDate,
  PlainDateTime,
  PlainMonthDay,
  PlainTime,
  PlainYearMonth,
  ZonedDateTime,
} = Temporal;

// Every type is made, printed and read again.
{
  const values = [
    [new PlainDate(2024, 2, 29), "2024-02-29"],
    [new PlainTime(1, 2, 3, 4, 5, 6), "01:02:03.004005006"],
    [new PlainDateTime(2024, 2, 29, 12, 30), "2024-02-29T12:30:00"],
    [new PlainYearMonth(2024, 2), "2024-02"],
    [new PlainMonthDay(2, 29), "02-29"],
    [new Instant(1n), "1970-01-01T00:00:00.000000001Z"],
    [new Duration(1, 2, 3, 4, 5, 6, 7, 8, 9, 10), "P1Y2M3W4DT5H6M7.00800901S"],
    [
      new ZonedDateTime(0n, "Europe/Berlin"),
      "1970-01-01T01:00:00+01:00[Europe/Berlin]",
    ],
    [new PlainDate(2024, 2, 29, "hebrew"), "2024-02-29[u-ca=hebrew]"],
  ];
  for (const [value, text] of values) {
    const type = value.constructor;
    assertEq(value.toString(), text, `${type.name} as text`);
    assertEq(value.toJSON(), text, `${type.name} as JSON`);
    assertEq(type.from(text).toString(), text, `${type.name} from a text`);
    assertEq(type.from(value).toString(), text, `${type.name} from itself`);
    assertEq(
      Object.prototype.toString.call(value),
      `[object Temporal.${type.name}]`,
      `${type.name}, name`,
    );
    assertThrows(TypeError, () => type(1, 1, 1), `${type.name} without new`);
    assertThrows(TypeError, () => value.valueOf(), `${type.name}, valueOf`);
    assertThrows(TypeError, () => value < value, `${type.name}, comparison`);
    class Derived extends type {}
    assertEq(
      Object.getPrototypeOf(Derived.from(text)),
      type.prototype,
      `${type.name}, from`,
    );
  }
}

// Fields, options and what scripts see of the order in which they are read.
{
  const log = [];
  const observe = (name, target) =>
    new Proxy(target, {
      get(object, key, receiver) {
        log.push(`${name}.${String(key)}`);
        return Reflect.get(object, key, receiver);
      },
    });
  const date = PlainDate.from(
    observe("fields", { year: 2023, month: 2, day: 31 }),
    observe("options", { overflow: "constrain" }),
  );
  assertEq(date.toString(), "2023-02-28", "the day is constrained");
  assertEq(
    log.join(),
    "fields.calendar,fields.day,fields.month,fields.monthCode,fields.year,options.overflow",
    "order of the reads",
  );
  assertThrows(
    RangeError,
    () =>
      PlainDate.from({ year: 2023, month: 2, day: 31 }, { overflow: "reject" }),
    "a day that doesn't exist",
  );
  assertThrows(
    TypeError,
    () => PlainDate.from({ year: 2023, day: 31 }),
    "no month",
  );
  assertThrows(
    TypeError,
    () => PlainDate.from({ year: 1e9, day: 1 }),
    "no month in a far year",
  );
  assertThrows(
    TypeError,
    () => PlainDate.from({ year: 2023, month: 1, day: 1 }, 1),
    "options",
  );
  assertThrows(
    TypeError,
    () => date.with({ year: 2024, calendar: "iso8601" }),
    "a calendar",
  );
  assertEq(date.with({ year: 2024, day: 29 }).toString(), "2024-02-29", "with");
}

// A month and a day keep the leap year of a year that is far out of range.
{
  const leap = { year: 1000000000000004, month: 2, day: 29 };
  const common = { year: 1000000000000005, month: 2, day: 29 };
  assertEq(PlainMonthDay.from(leap).toString(), "02-29", "a leap year");
  assertEq(PlainMonthDay.from(common).toString(), "02-28", "a common year");
}

// Texts.
{
  assertEq(PlainTime.from("1245").toString(), "12:45:00", "hours and minutes");
  assertEq(
    PlainTime.from("1200").toString(),
    "12:00:00",
    "not the day 0 of December",
  );
  assertEq(PlainTime.from("0230").toString(), "02:30:00", "not February 30");
  assertEq(
    PlainTime.from("2020-0101").toString(),
    "20:20:00",
    "with an offset",
  );
  assertEq(PlainTime.from("T1214").toString(), "12:14:00", "with a designator");
  for (const text of [
    "1214",
    "12-14",
    "202112",
    "2021-12",
    "1214[UTC]",
    "12:14Z",
    "24:00",
  ]) {
    assertThrows(RangeError, () => PlainTime.from(text), text);
  }
  const zoned = new ZonedDateTime(0n, "UTC");
  assertEq(
    zoned.withTimeZone("1230-0100").timeZoneId,
    "-01:00",
    "the offset of a time",
  );
  assertThrows(
    RangeError,
    () => zoned.withTimeZone("1230Z"),
    "a time has no Z",
  );
  assertEq(
    PlainDate.from("2020-01-01[A/_b.c-1]").toString(),
    "2020-01-01",
    "any zone name",
  );
  for (const text of [
    "2020-01-01[A/1]",
    "2020-01-01[!foo=bar]",
    "2020-01-01T00:00Z",
    "-000000-01-01",
    "2020-1-1",
    "2021-02-29",
    "2020-01-01[u-ca=iso8601][!u-ca=iso8601]",
  ]) {
    assertThrows(RangeError, () => PlainDate.from(text), text);
  }
  assertEq(
    Duration.from("-PT1.5H").toString(),
    "-PT1H30M",
    "a fraction of an hour",
  );
  for (const text of [
    "P1D2D",
    "PT1S1S",
    "P1M1Y",
    "P",
    "PT",
    "P9223372036854775808D",
    "PT1.5H1M",
  ]) {
    assertThrows(RangeError, () => Duration.from(text), text);
  }
}

// Arithmetic, rounding and differences.
{
  const start = PlainDate.from("2024-01-31");
  assertEq(start.add({ months: 1 }).toString(), "2024-02-29", "a month later");
  assertEq(
    start.until("2024-12-25", { largestUnit: "month" }).toString(),
    "P10M25D",
    "until",
  );
  assertEq(
    Duration.from({ hours: 36, minutes: 31 })
      .round({ largestUnit: "day", smallestUnit: "hour" })
      .toString(),
    "P1DT13H",
    "round",
  );
  assertEq(
    Duration.from({ months: 1 }).total({
      unit: "day",
      relativeTo: "2024-02-01",
    }),
    29,
    "total of a month",
  );
  assertEq(
    Duration.compare("P1M", "P30D", { relativeTo: "2024-02-01" }),
    -1,
    "compare",
  );
  assertThrows(
    RangeError,
    () => Duration.compare("P1M", "P30D"),
    "compare without a date",
  );
  // Germany's clocks go forward on 2024-03-31 at 2:00.
  const night = ZonedDateTime.from("2024-03-30T12:00[Europe/Berlin]");
  assertEq(
    night.add({ days: 1 }).toString(),
    "2024-03-31T12:00:00+02:00[Europe/Berlin]",
    "a day",
  );
  assertEq(
    night.add({ hours: 24 }).toString(),
    "2024-03-31T13:00:00+02:00[Europe/Berlin]",
    "24 hours",
  );
  assertEq(night.add({ days: 1 }).hoursInDay, 23, "a short day");
  assertEq(
    night.getTimeZoneTransition("next").toString(),
    "2024-03-31T03:00:00+02:00[Europe/Berlin]",
    "the next change",
  );
  assertThrows(
    RangeError,
    () =>
      ZonedDateTime.from("2024-03-31T02:30[Europe/Berlin]", {
        disambiguation: "reject",
      }),
    "a time that doesn't exist",
  );
}

// The clock, and the way from Date.
{
  const before = Date.now();
  const now = Now.instant().epochMilliseconds;
  const after = Date.now();
  if (now < before || now > after) {
    throw new Error("Temporal.Now and Date.now have different clocks");
  }
  assertEq(
    new Date(1.5e12).toTemporalInstant().epochMilliseconds,
    1.5e12,
    "from a Date",
  );
  assertThrows(
    RangeError,
    () => new Date(NaN).toTemporalInstant(),
    "from an invalid Date",
  );
  assertEq(Now.zonedDateTimeISO("UTC").timeZoneId, "UTC", "a time zone");
  assertEq(Now.plainDateISO() instanceof PlainDate, true, "today");
}

// The values stay right while memory is collected.
{
  const values = [];
  for (let index = 0; index < 200; index++) {
    const date = new PlainDate(2000, 1, 1).add({ days: index });
    values.push(
      date,
      date.toZonedDateTime({ timeZone: "Asia/Tokyo", plainTime: { hour: 5 } }),
    );
    if (index % 20 === 0) new ArrayBuffer(4_000_000);
  }
  for (let index = 0; index < 200; index++) {
    assertEq(
      PlainDate.compare(values[0].add({ days: index }), values[2 * index]),
      0,
      "a date",
    );
    assertEq(values[2 * index + 1].hour, 5, "a time");
    assertEq(
      values[2 * index + 1].toPlainDate().equals(values[2 * index]),
      true,
      "a day",
    );
  }
}

// Every subclass gets its own prototype, and the arguments survive a collection
// that starts while they are read.
{
  class MyDate extends PlainDate {}
  const collecting = (value) => ({
    valueOf() {
      new ArrayBuffer(4_000_000);
      return value;
    },
  });
  const date = new MyDate(
    collecting(2020),
    collecting(2),
    collecting(3),
    "gregory",
  );
  assertEq(date instanceof MyDate, true, "a subclass");
  assertEq(
    date.toString(),
    "2020-02-03[u-ca=gregory]",
    "arguments and collections",
  );
}
