#!/usr/bin/env bun
import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import { resolve } from "node:path";

const app = import.meta.dir;
const out = resolve(app, process.env.GLASS_LETTERS_PROOF_OUT ?? "artifacts/ios-proof");
await mkdir(out, { recursive: true });

async function drive(operations) {
  const child = Bun.spawn(
    [process.execPath, "exact.mjs", "agent", "ios", "--touch", "platform", "--json", ...operations],
    { cwd: app, stdout: "pipe", stderr: "inherit" },
  );
  const [stdout, exit] = await Promise.all([new Response(child.stdout).text(), child.exited]);
  if (exit !== 0) throw new Error(`The Exact iOS driver exited with status ${exit}`);
  return stdout.split("\n").filter(line => line.startsWith("{")).map(line => JSON.parse(line));
}

function check(label, condition) {
  assert.ok(condition, label);
  console.log(`PASS ${label}`);
}

function poses(snapshot) {
  return new Map(snapshot.entities
    .filter(entity => entity.name?.startsWith("berry-"))
    .map(entity => [entity.name, entity.components.Transform.position]));
}

function moved(before, after) {
  const last = poses(after);
  return [...poses(before)].some(([name, p]) => {
    const q = last.get(name);
    return q && Math.hypot(...p.map((value, i) => value - q[i])) > 0.005;
  });
}

// Read the canvas in points. The thumbnail targets below describe the E
// at its opening camera on a portrait iPhone, independent of pixel scale.
const [layout] = await drive(["layout world"]);
const { w, h } = layout.node.geometry.presented;
assert.ok(w < h, "Use a portrait iPhone simulator");
const point = (x, y) => `${Math.round(w * x)} ${Math.round(h * y)}`;
const replies = await drive([
  "clock +1500",
  "state world",
  "state world:*",
  "state world:camera",
  `screenshot ${resolve(out, "letter-e.png")}`,
  `tap world at ${point(0.61, 0.25)}`,
  "clock +150",
  "state world",
  "state world:*",
  `tap world at ${point(0.61, 0.357)}`,
  "clock +100",
  "state world",
  `tap world drag 64 0 from ${point(0.44, 0.51)}`,
  "clock +120",
  "state world",
  "state world:camera",
  `screenshot ${resolve(out, "orbit.png")}`,
  "tap shake",
  "clock +320",
  `screenshot ${resolve(out, "shake.png")}`,
  "state world",
  "logs",
  "tap sound",
  "tap shake",
  "clock +250",
  "state world",
  "tap reset",
  "clock +900",
  "state world",
  `screenshot ${resolve(out, "reset.png")}`,
  "tap switch-scene",
  "clock +1500",
  "state world",
  "state world:*",
  `screenshot ${resolve(out, "berry-preview.png")}`,
]);
const [initial, tap, gap, orbit, shake, muted, reset, word] = replies
  .filter(reply => reply.world?.published).map(reply => reply.world);
const [beforeTap, afterTap, wordEntities] = replies.filter(reply => Array.isArray(reply.entities));
const [beforeOrbit, afterOrbit] = replies.filter(reply => reply.entity?.name === "camera");
await Bun.write(resolve(out, "capture.json"), JSON.stringify({
  canvas: { w, h }, settledMs: 1500,
  camera: beforeOrbit.entity.components.Transform,
  orbitCamera: afterOrbit.entity.components.Transform,
  fruit: Object.fromEntries(poses(beforeTap)),
}, null, 2));
const soundStarted = replies
  .filter(reply => Array.isArray(reply.world))
  .flatMap(reply => reply.world.flatMap(entry => entry.lines ?? []))
  .some(line => /\bsfx (berry|glass)-[123] at ui gain /.test(line));

check("The E is ready with all six collision samples", initial.ready && initial.published.glyph_count === 1
  && initial.assets.filter(asset => asset.state === "Loaded").length === 6);
check("A native tap hits the top arm and moves nearby berries", tap.published.last_hit_slot === 0
  && tap.published.taps === initial.published.taps + 1 && moved(beforeTap, afterTap));
check("The open gap produces no hit", gap.published.taps === tap.published.taps);
check("A native drag orbits the camera without adding a tap", orbit.published.taps === tap.published.taps
  && JSON.stringify(beforeOrbit.entity.components.Transform.position)
    !== JSON.stringify(afterOrbit.entity.components.Transform.position));
check("Shake generates physical contacts and starts collision samples", shake.published.shakes === 1
  && shake.published.berry_impacts + shake.published.glass_impacts > 0 && soundStarted);
check("Mute stops audio while shaking still runs", muted.args.muted
  && muted.audio.voices.length === 0 && muted.published.shakes === 2);
check("Reset restores the E arrangement and preserves mute", reset.published.glyph_count === 1
  && reset.published.shakes === 0 && reset.args.muted);
const populatedSlots = new Set(wordEntities.entities.filter(entity => entity.name?.startsWith("berry-"))
  .map(entity => entity.name.split("-")[1]));
check("BERRY renders five independently populated glyphs", word.ready && word.published.glyph_count === 5
  && populatedSlots.size === 5);
console.log(`Simulator captures: ${out}`);
