import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import ts from "typescript";
async function sourceModule(path) {
  const source = readFileSync(new URL(path, import.meta.url), "utf8");
  const { outputText } = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2020 } });
  return import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);
}
const { translate, normalizeLanguage, ru } = await sourceModule("../src/lib/translations.ts");
const { createPreviewCache } = await sourceModule("../src/lib/preview-cache.ts");
const { normalizeSettings } = await sourceModule("../src/lib/settings.ts");

test("language switching interpolates labels and preserves filenames literally", () => {
  assert.equal(translate("ru", "Converter"), "Конвертер");
  assert.equal(translate("en", "Converter"), "Converter");
  assert.equal(translate("ru", "Remove {name}", { name: "$& {name}.mp4" }), "Удалить $& {name}.mp4");
  assert.equal(translate("en", "Files: {count}", { count: 3 }), "Files: 3");
  assert.equal(normalizeLanguage(null, "ru-RU"), "ru");
  assert.equal(normalizeLanguage("en", "ru-RU"), "en");
  assert.equal(normalizeLanguage("invalid", "en-US"), "en");
});

test("translations keep the same interpolation placeholders", () => {
  for (const [en, translated] of Object.entries(ru)) {
    assert.ok(translated.trim());
    assert.deepEqual((en.match(/\{\w+\}/g) ?? []).sort(), (translated.match(/\{\w+\}/g) ?? []).sort(), en);
  }
});

test("older settings gain safe performance defaults", () => {
  const old = normalizeSettings({ defaultEncoding: { preset: "slow" } });
  assert.equal(old.parallelJobs, 2); assert.equal(old.gpuAcceleration, false);
  for (const parallelJobs of [0, 9, -1, 1.5, "4"]) assert.equal(normalizeSettings({ parallelJobs }).parallelJobs, 2);
  assert.equal(normalizeSettings({ parallelJobs: 8, defaultEncoding: { hardware: "nvidia" } }).gpuAcceleration, true);
  assert.equal(normalizeSettings({ defaultEncoding: { hardware: { invalid: true } } }).gpuAcceleration, false);
});

test("preview loads are deduplicated and bounded", async () => {
  const cache = createPreviewCache(32, 2);
  let active = 0, peak = 0, calls = 0;
  const load = async () => { calls++; active++; peak = Math.max(peak, active); await new Promise(resolve => setImmediate(resolve)); active--; return 42; };
  const first = cache.get("same", load);
  assert.equal(cache.get("same", load), first);
  const promises = Array.from({ length: 10 }, (_, index) => cache.get(`file-${index}`, load));
  assert.deepEqual(await Promise.all([first, ...promises]), Array(11).fill(42));
  assert.equal(calls, 11); assert.equal(peak, 2);
});

test("failed previews can be retried", async () => {
  const cache = createPreviewCache();
  await assert.rejects(cache.get("broken", async () => { throw new Error("Unavailable"); }));
  assert.equal(await cache.get("broken", async () => 7), 7);
});
