import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import vm from "node:vm";

const source = fs.readFileSync(new URL("../src/common.js", import.meta.url), "utf8");
const sandbox = { window: {} };
vm.createContext(sandbox);
vm.runInContext(source, sandbox);
const VP = sandbox.window.VP;

test("six built-in pets and seven states are declared", () => {
  assert.equal(VP.BUILTINS.length, 6);
  assert.equal(VP.STATE_KEYS.length, 7);
  assert.equal(VP.ANIMS.length, 11);
  assert.equal(new Set(VP.ANIMS.map((anim) => anim.id)).size, 11);
});

test("every built-in pet renders all seven states as a valid SVG shell", () => {
  for (const pet of VP.BUILTINS) {
    for (const state of VP.STATE_KEYS) {
      const svg = VP.builtinSvg(pet.id, state);
      assert.match(svg, /^<svg /, `${pet.id}/${state} should start with svg`);
      assert.match(svg, /<\/svg>$/);
      assert.match(svg, /viewBox="-3 -3 126 126"/);
      assert.ok(!svg.includes("undefined"), `${pet.id}/${state} has undefined`);
      assert.ok(!svg.includes("NaN"), `${pet.id}/${state} has NaN`);
      assert.equal((svg.match(/<svg\b/g) || []).length, 1);
    }
  }
});

test("each pet has seven distinct state drawings", () => {
  for (const pet of VP.BUILTINS) {
    const drawings = new Set(VP.STATE_KEYS.map((state) => VP.builtinSvg(pet.id, state)));
    assert.equal(drawings.size, 7, `${pet.id} should vary every state`);
  }
});

test("gradient identifiers carry their pet prefix", () => {
  for (const pet of VP.BUILTINS) {
    const svg = VP.builtinSvg(pet.id, "idle");
    assert.ok(svg.includes(`id="vp-${pet.id}-fur"`));
    assert.ok(svg.includes(`url(#vp-${pet.id}-fur)`));
  }
});

test("children do not reuse another character's gradient identifiers", () => {
  const cat = VP.builtinSvg("cat", "idle");
  const pika = VP.builtinSvg("pikachu", "idle");
  assert.ok(cat.includes("vp-cat-fur"));
  assert.ok(!cat.includes("vp-pikachu-fur"));
  assert.ok(pika.includes("vp-pikachu-fur"));
  assert.ok(!pika.includes("vp-cat-fur"));
});

test("built-in SVGs have the shared cat animation scope", () => {
  for (const pet of VP.BUILTINS) {
    assert.match(VP.builtinSvg(pet.id, "idle"), /class="cat vp-pet vp-/);
  }
});

test("state props use the expected animation hooks", () => {
  const expected = {
    sleeping: "zzz",
    thinking: "dot",
    working: "keyboard",
    waiting: "alert",
    done: "spark",
    error: "sweat",
  };
  for (const [state, hook] of Object.entries(expected)) {
    assert.ok(VP.builtinSvg("cat", state).includes(hook), `${state} should include ${hook}`);
  }
  assert.ok(!VP.builtinSvg("cat", "idle").includes('class="zzz"'));
});

test("eyes vary for all seven states", () => {
  const unique = new Set(VP.STATE_KEYS.map((state) => VP.eyesSvg(state)));
  assert.equal(unique.size, 7);
});

test("mouths vary for all seven states", () => {
  const unique = new Set(VP.STATE_KEYS.map((state) => VP.mouthSvg(state)));
  assert.equal(unique.size, 7);
});

test("animFor uses valid per-state choices and falls back to defaults", () => {
  const pet = {
    anims: { idle: "spin", thinking: "not-an-animation" },
    speed: 1,
  };
  assert.equal(VP.animFor(pet, "idle"), "spin");
  assert.equal(VP.animFor(pet, "thinking"), VP.DEFAULT_ANIMS.thinking);
  assert.equal(VP.animFor(null, "working"), "bounce");
  assert.equal(VP.animFor({ anims: {} }, "waiting"), "jump");
});

test("elapsed formatting uses readable units", () => {
  assert.equal(VP.formatElapsed(0), "0 秒");
  assert.equal(VP.formatElapsed(42_000), "42 秒");
  assert.equal(VP.formatElapsed(125_000), "2 分 5 秒");
  assert.equal(VP.formatElapsed(3_725_000), "1 小时 2 分");
});

test("builtin and custom names are resolved for accessibility", () => {
  assert.equal(VP.petName(null, "cat"), "黑猫警长");
  assert.equal(VP.petName({ pets: [{ id: "pet-1", name: "团子" }] }, "pet-1"), "团子");
  assert.equal(VP.petName({ pets: [] }, "missing"), "黑猫警长");
});

test("DeepSeek Harness has a source label for hook sessions", () => {
  assert.equal(VP.SOURCE_LABELS.deepseek, "DeepSeek Harness");
});
