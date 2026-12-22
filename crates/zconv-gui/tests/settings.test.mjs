import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import ts from "typescript";

// Use the project's compiler so the tests also work on Node builds without TS support.
const source = readFileSync(new URL("../src/lib/settings.ts", import.meta.url), "utf8");
const { outputText } = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2020 } });
const { defaultEncodingOptions, normalizeSettings, loadSettings, buildEncodingOptions, buildGlobalOptions, isResolutionAvailable, resolveEncodingOptions } = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);

test("invalid stored values fall back to usable settings", () => {
  for (const value of [null, [], 42, "settings", {
    naming: { mode: null, text: { invalid: true } },
    defaultEncoding: { preset: null, quality: [], maxHeight: 721, frameRate: -1, threads: 0, audioBitrate: "128" },
    extraOptions: [],
  }]) {
    assert.deepEqual(normalizeSettings(value), {
      naming: { mode: "suffix", text: "_converted" },
      defaultEncoding: defaultEncodingOptions,
      gpuAcceleration: false, recordHistory: false, threads: null, audioBitrate: null,
      extraOptions: "",
      parallelJobs: 2,
    });
  }
});

test("valid saved choices survive loading", () => {
  const settings = {
    naming: { mode: "prefix", text: "ready_" },
    defaultEncoding: { resolution: "720p", frameRate: 30 },
    gpuAcceleration: true, recordHistory: true, threads: 4, audioBitrate: 192,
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
  assert.equal(migrated.gpuAcceleration, true); assert.equal(migrated.threads, 8); assert.equal(migrated.audioBitrate, 160);
  assert.deepEqual(buildEncodingOptions(migrated.defaultEncoding), { maxWidth: 1280, maxHeight: 720, frameRate: 25 });
});

test("GPU and history switches persist independently of old accelerator choices", () => {
  const enabled = normalizeSettings({ hardware: "software", gpuAcceleration: true, recordHistory: true });
  assert.equal(enabled.gpuAcceleration, true);
  assert.equal(enabled.recordHistory, true);
  const disabled = normalizeSettings({ hardware: "nvidia", gpuAcceleration: false, recordHistory: "true" });
  assert.equal(disabled.gpuAcceleration, false);
  assert.equal(disabled.recordHistory, false);
  assert.equal(buildGlobalOptions(disabled).hardware, "software");
});

test("per-file requests contain only resolution and FPS; global choices stay separate", () => {
  const video = { resolution: "1080p", frameRate: null, hardware: "apple", threads: 1, preset: "slow" };
  assert.deepEqual(buildEncodingOptions(video), { maxWidth: 1920, maxHeight: 1080, frameRate: null });
  const settings = normalizeSettings({ hardware: "intel", threads: 4, defaultEncoding: video });
  assert.deepEqual(buildGlobalOptions(settings), { hardware: "auto", threads: 4, audioBitrate: null });
  assert.deepEqual(buildEncodingOptions(defaultEncodingOptions), { maxWidth: null, maxHeight: null, frameRate: null });
});

test("resolution choices exclude upscaling for landscape and portrait sources", () => {
  for (const source of [{ width: 1280, height: 720 }, { width: 720, height: 1280 }]) {
    assert.equal(isResolutionAvailable("360p", source), true);
    assert.equal(isResolutionAvailable("720p", source), true);
    assert.equal(isResolutionAvailable("1080p", source), false);
    assert.equal(isResolutionAvailable("2160p", source), false);
  }
  assert.equal(isResolutionAvailable("2160p", { width: 3840, height: 1600 }), true);
  assert.equal(isResolutionAvailable("2160p", { width: 7680, height: 4320 }), true);
});

test("unknown, audio-only and invalid dimensions offer only original size", () => {
  for (const source of [undefined, null, { width: 0, height: 720 }, { width: NaN, height: 1080 }, { width: 1920, height: Infinity }]) {
    assert.equal(isResolutionAvailable("original", source), true);
    assert.equal(isResolutionAvailable("360p", source), false);
  }
});

test("a batch profile preserves smaller files and retains their FPS choice", () => {
  const choice = { resolution: "1080p", frameRate: 25 };
  const sources = [{ width: 3840, height: 2160 }, { width: 640, height: 360 }];
  assert.equal(sources.some(source => isResolutionAvailable("1080p", source)), true);
  assert.deepEqual(sources.map(source => buildEncodingOptions(resolveEncodingOptions(choice, source))), [
    { maxWidth: 1920, maxHeight: 1080, frameRate: 25 },
    { maxWidth: null, maxHeight: null, frameRate: 25 },
  ]);
  assert.deepEqual(choice, { resolution: "1080p", frameRate: 25 });
  assert.deepEqual(resolveEncodingOptions(choice, null), { resolution: "original", frameRate: 25 });
});
