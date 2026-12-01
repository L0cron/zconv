import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import ts from "typescript";

// Use the project's compiler so the tests also work on Node builds without TS support.
const source = readFileSync(new URL("../src/lib/settings.ts", import.meta.url), "utf8");
const { outputText } = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2020 } });
const { defaultEncodingOptions, normalizeSettings, loadSettings, buildEncodingOptions, buildGlobalOptions } = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);

test("invalid stored values fall back to usable settings", () => {
  for (const value of [null, [], 42, "settings", {
    naming: { mode: null, text: { invalid: true } },
    defaultEncoding: { preset: null, quality: [], maxHeight: 721, frameRate: -1, threads: 0, audioBitrate: "128" },
    extraOptions: [],
  }]) {
    assert.deepEqual(normalizeSettings(value), {
      naming: { mode: "suffix", text: "_converted" },
      defaultEncoding: defaultEncodingOptions,
      hardware: "software", threads: null, audioBitrate: null,
      extraOptions: "",
      parallelJobs: 2,
    });
  }
});

test("valid saved choices survive loading", () => {
  const settings = {
    naming: { mode: "prefix", text: "ready_" },
    defaultEncoding: { resolution: "720p", frameRate: 30 },
    hardware: "auto", threads: 4, audioBitrate: 192,
    extraOptions: "-g 120\n-metadata title=Sample video",
    parallelJobs: 4,
  };
  assert.deepEqual(normalizeSettings(settings), settings);
});

test("invalid filename text is not used for future conversions", () => {
  for (const text of ["../outside", "\\path", "bad\0name", "   "]) {
    assert.equal(normalizeSettings({ naming: { text } }).naming.text, "_converted");
  }
});

test("unreadable storage and malformed JSON do not prevent startup", () => {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  try {
    for (const getItem of [() => "{invalid JSON", () => { throw new Error("Storage unavailable"); }]) {
      Object.defineProperty(globalThis, "localStorage", { configurable: true, value: { getItem } });
      assert.deepEqual(loadSettings(), normalizeSettings(null));
    }
  } finally {
    if (descriptor) Object.defineProperty(globalThis, "localStorage", descriptor);
    else delete globalThis.localStorage;
  }
});

test("legacy encoding preferences migrate into global settings and resolution", () => {
  const migrated = normalizeSettings({ defaultEncoding: { preset: "slow", quality: "high", maxHeight: 720, frameRate: 25, hardware: "nvidia", threads: 8, audioBitrate: 160 } });
  assert.deepEqual(migrated.defaultEncoding, { resolution: "720p", frameRate: 25 });
  assert.equal(migrated.hardware, "nvidia"); assert.equal(migrated.threads, 8); assert.equal(migrated.audioBitrate, 160);
  assert.deepEqual(buildEncodingOptions(migrated.defaultEncoding), { maxWidth: 1280, maxHeight: 720, frameRate: 25 });
});

test("per-file requests contain only resolution and FPS; global choices stay separate", () => {
  const video = { resolution: "1080p", frameRate: null, hardware: "apple", threads: 1, preset: "slow" };
  assert.deepEqual(buildEncodingOptions(video), { maxWidth: 1920, maxHeight: 1080, frameRate: null });
  const settings = normalizeSettings({ hardware: "intel", threads: 4, defaultEncoding: video });
  assert.deepEqual(buildGlobalOptions(settings), { hardware: "intel", threads: 4, audioBitrate: null });
  assert.deepEqual(buildEncodingOptions(defaultEncodingOptions), { maxWidth: null, maxHeight: null, frameRate: null });
});
