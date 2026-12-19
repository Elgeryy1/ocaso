#!/usr/bin/env node
// Checks Ocaso's store catalogue (tienda/catalogo-3.json). Node 20+, no dependencies.
//
//   node tienda/comprobar.mjs                 the rules Ocaso applies, offline (exit 1 on a problem)
//   node tienda/comprobar.mjs --online        also: every download exists and matches its SHA-256 and
//                                             size, every repository still exists, is not archived
//                                             and keeps its license
//   node tienda/comprobar.mjs --online --novedades
//                                             also: newer releases of each mod and GitHub projects
//                                             that look like new mods, as proposals
//   --informe FILE   writes the report as Markdown (for the GitHub issue)
//   --propuesta FILE writes a catalogue with the newer releases added as new builds (same file
//                    layout as the current build, new URL, hash, size and date): a PROPOSAL that a
//                    person checks and merges; nothing is published by this script.
//
// GITHUB_TOKEN, when set, is used for the GitHub API (more requests per hour).

import { readFileSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const online = args.includes("--online");
const novedades = args.includes("--novedades");
const opt = (name) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : null; };

const CATEGORIES = ["gameplay", "vehicles", "graphics", "performance", "textures", "characters", "clothing", "sound", "roleplay", "ai", "combat", "cameras", "interface", "controllers", "maps", "menus", "frameworks", "tools"];
const PORTS = ["larpcity", "vodka"];
const MAX_DOWNLOAD = 512 * 1024 * 1024; // Ocaso 3.1.1 and later; older ones stop at 256 MiB

const problems = [];
const notes = [];
const proposals = [];
const problem = (id, text) => problems.push(`**${id}**: ${text}`);

function cmpVersion(a, b) {
  const split = (s) => {
    s = s.trim().replace(/^[vV]/, "");
    const i = s.search(/[-+]/);
    const core = i >= 0 ? s.slice(0, i) : s;
    return [core.split(".").map((x) => parseInt(x, 10) || 0), i >= 0 ? s.slice(i + 1) : ""];
  };
  const [na, pa] = split(a);
  const [nb, pb] = split(b);
  for (let i = 0; i < Math.max(na.length, nb.length); i++) {
    const d = (na[i] ?? 0) - (nb[i] ?? 0);
    if (d) return Math.sign(d);
  }
  if (!pa && pb) return 1;
  if (pa && !pb) return -1;
  return pa < pb ? -1 : pa > pb ? 1 : 0;
}

function safeRel(p) {
  return !(p.includes(":") || p.startsWith("/") || p.startsWith("\\") || p.split(/[\\/]/).some((c) => c === ".." || c === "."));
}

function imageAllowed(page, url) {
  const repo = page.replace(/\/$/, "").replace("https://github.com/", "");
  return url.startsWith(`https://raw.githubusercontent.com/${repo}/`) || url.startsWith(`https://github.com/${repo}/raw/`) || url.startsWith("https://github.com/user-attachments/assets/") || url.startsWith("https://user-images.githubusercontent.com/");
}

// Keys as tienda.rs normalize_hotkey writes them: up to three, Ctrl/Shift/Alt first and one other key
// last ("F11", "Ctrl+Shift+O"). The catalogue must already use that spelling.
const KEY_NAMES = ["Insert", "Delete", "Home", "End", "PgUp", "PgDn", "Up", "Down", "Left", "Right", "Space", "Tab", "Enter", "Esc", "Backspace", "Pause", "ScrollLock", "PrintScreen", "CapsLock", "NumLock", "Menu"];
const MAX_HOTKEYS = 8;
function hotkeyOk(k) {
  if (typeof k !== "string") return false;
  const parts = k.split("+");
  if (parts.length < 1 || parts.length > 3) return false;
  const key = parts.pop();
  const mods = ["Ctrl", "Shift", "Alt"].filter((m) => parts.includes(m));
  if (mods.length !== parts.length || mods.join("+") !== parts.join("+")) return false; // known, once each, in order
  return /^F([1-9]|1[0-9]|2[0-4])$/.test(key) || /^[A-Z0-9]$/.test(key) || /^Num[0-9]$/.test(key) || KEY_NAMES.includes(key) || (key.length === 1 && ";=,-./`[\\]'".includes(key));
}
function checkHotkeys(where, list) {
  if (list === undefined) return;
  if (!Array.isArray(list) || list.length > MAX_HOTKEYS) { problem(where, `hotkeys debe ser una lista de hasta ${MAX_HOTKEYS} teclas`); return; }
  for (const k of list) if (!hotkeyOk(k)) problem(where, `tecla no válida: ${JSON.stringify(k)} (escríbela como F11 o Ctrl+Shift+O)`);
  if (new Set(list).size !== list.length) problem(where, "una tecla repetida en hotkeys");
}

// ---------- the rules Ocaso applies (tienda.rs check_entry) and the catalogue's own consistency ----------

function checkOffline(c) {
  if (c.version !== 3) problem("catálogo", `version debe ser 3, es ${c.version}`);
  if (!Array.isArray(c.mods)) { problem("catálogo", "falta mods"); return; }
  const ids = new Set();
  for (const e of c.mods) {
    const id = e.id ?? "(sin id)";
    if (!/^[a-z0-9-]+$/.test(e.id ?? "")) problem(id, "identificador no válido");
    if (ids.has(e.id)) problem(id, "identificador repetido");
    ids.add(e.id);
    for (const k of ["name", "author", "page", "license", "about"]) if (!e[k]) problem(id, `falta ${k}`);
    const repo = (e.page ?? "").replace(/\/$/, "");
    if (!repo.startsWith("https://github.com/") || repo.split("/").length !== 5) problem(id, "su página no es un repositorio de GitHub");
    if (!CATEGORIES.includes(e.category)) problem(id, `categoría desconocida: ${e.category}`);
    if (!e.about_en) problem(id, "falta about_en");
    if (e.loader && (/[\\/]/.test(e.loader) || e.loader.includes(".."))) problem(id, "cargador no válido");
    for (const u of e.images ?? []) if (!imageAllowed(e.page, u)) problem(id, `imagen fuera del GitHub del mod: ${u}`);
    checkHotkeys(id, e.hotkeys);
    if (!e.builds?.length) problem(id, "sin builds");
    for (const b of e.builds ?? []) {
      const v = `${id} ${b.version}`;
      if (!b.version || /[\\/:]/.test(b.version)) problem(v, "versión no válida");
      if (!b.ports?.length || b.ports.some((p) => !PORTS.includes(p))) problem(v, `ports no válidos: ${b.ports}`);
      if (!b.url?.startsWith(`${repo}/releases/download/`)) problem(v, "la descarga no es una release de su propio repositorio");
      if (!/^[0-9a-f]{64}$/i.test(b.sha256 ?? "")) problem(v, "falta el SHA-256");
      if (!(b.size > 0) || b.size > MAX_DOWNLOAD) problem(v, "tamaño no válido");
      if (!/^\d{4}-\d{2}-\d{2}$/.test(b.date ?? "")) problem(v, "falta la fecha (AAAA-MM-DD)");
      if (!b.library && !(b.beside_exe ?? []).length) problem(v, "no dice dónde van sus archivos");
      checkHotkeys(v, b.hotkeys);
      for (const p of [...(b.beside_exe ?? []), ...(b.library_only ?? []), ...(b.keep ?? []), b.beside_dir ?? "", b.beside_base ?? ""]) if (p && !safeRel(p)) problem(v, `ruta no válida: ${p}`);
    }
  }
  for (const e of c.mods) {
    for (const r of (e.requires ?? []).flatMap((r) => r.split("|"))) if (!ids.has(r)) problem(e.id, `necesita ${r}, que no está en la tienda`);
    for (const r of e.conflicts ?? []) if (!ids.has(r)) problem(e.id, `incompatible con ${r}, que no está en la tienda`);
    if ((e.requires ?? []).some((r) => (e.conflicts ?? []).includes(r))) problem(e.id, "necesita y choca con el mismo mod");
  }
  // dependency cycles
  const byId = Object.fromEntries(c.mods.map((e) => [e.id, e]));
  const visit = (id, stack) => {
    if (stack.includes(id)) { problem(id, `dependencia circular: ${[...stack, id].join(" > ")}`); return; }
    for (const r of (byId[id]?.requires ?? []).flatMap((r) => r.split("|"))) visit(r, [...stack, id]);
  };
  for (const e of c.mods) visit(e.id, []);
  // packs: every mod exists, no two with the same loader or a declared conflict, per port
  for (const p of c.packs ?? []) {
    if (!p.id || !p.name || !p.about || !p.mods?.length) problem(`pack ${p.id}`, "incompleto");
    for (const port of PORTS) {
      const want = new Set();
      const add = (id) => { if (want.has(id)) return; const e = byId[id]; if (!e) { problem(`pack ${p.id}`, `${id} no está en la tienda`); return; } if (!e.builds.some((b) => b.ports.includes(port))) return; want.add(id); (e.requires ?? []).forEach((r) => { const alts = r.split("|"); if (!alts.some((a) => want.has(a))) add(alts.find((a) => byId[a]?.builds.some((b) => b.ports.includes(port))) ?? alts[0]); }); };
      p.mods.forEach(add);
      const list = [...want].map((id) => byId[id]);
      for (let i = 0; i < list.length; i++) for (let j = i + 1; j < list.length; j++) {
        const [a, b] = [list[i], list[j]];
        if ((a.conflicts ?? []).includes(b.id) || (b.conflicts ?? []).includes(a.id)) problem(`pack ${p.id}`, `${a.id} y ${b.id} no funcionan juntos (${port})`);
        if (a.loader && a.loader.toLowerCase() === (b.loader ?? "").toLowerCase()) problem(`pack ${p.id}`, `${a.id} y ${b.id} usan el mismo cargador (${port})`);
      }
    }
  }
}

// ---------- online ----------

async function gh(path) {
  const r = await fetch(`https://api.github.com/${path}`, { headers: { "User-Agent": "ocaso-tienda", Accept: "application/vnd.github+json", ...(process.env.GITHUB_TOKEN ? { Authorization: `Bearer ${process.env.GITHUB_TOKEN}` } : {}) } });
  if (r.status === 404) return null;
  if (!r.ok) throw new Error(`GitHub ${r.status} en ${path}`);
  return r.json();
}

async function hashOf(url) {
  const r = await fetch(url, { headers: { "User-Agent": "ocaso-tienda" }, redirect: "follow" });
  if (!r.ok) return { status: r.status };
  const h = createHash("sha256");
  let size = 0;
  for await (const chunk of r.body) {
    size += chunk.length;
    if (size > MAX_DOWNLOAD) return { status: "demasiado grande" };
    h.update(chunk);
  }
  return { status: 200, sha256: h.digest("hex"), size };
}

async function checkOnline(c, proposal) {
  for (const e of c.mods) {
    const repo = e.page.replace(/\/$/, "").replace("https://github.com/", "");
    const info = await gh(`repos/${repo}`);
    if (!info) { problem(e.id, `el repositorio ${repo} ya no existe: quítalo de la tienda`); continue; }
    if (info.full_name.toLowerCase() !== repo.toLowerCase()) notes.push(`${e.id}: el repositorio se ha movido a ${info.full_name}`);
    if (info.archived) notes.push(`${e.id}: su autor ha archivado el repositorio (ya no se actualiza)`);
    const lic = info.license?.spdx_id ?? "NOASSERTION";
    if (lic !== "NOASSERTION" && lic !== e.license) problem(e.id, `la licencia ha cambiado: el catálogo dice ${e.license}, GitHub dice ${lic}`);
    if (!info.license) problem(e.id, "el repositorio ya no tiene licencia");
    for (const b of e.builds) {
      const got = await hashOf(b.url);
      if (got.status !== 200) problem(`${e.id} ${b.version}`, `la descarga responde ${got.status}: ${b.url}`);
      else if (got.sha256 !== b.sha256.toLowerCase()) problem(`${e.id} ${b.version}`, `el SHA-256 ya no coincide (el autor cambió el archivo): ${got.sha256}`);
      else if (got.size !== b.size) problem(`${e.id} ${b.version}`, `el tamaño no coincide: ${got.size}`);
    }
    if (!novedades) continue;
    const latest = await gh(`repos/${repo}/releases/latest`);
    if (!latest) continue;
    const newest = [...e.builds].sort((a, b) => cmpVersion(b.version, a.version))[0];
    const tag = latest.tag_name.replace(/^v/, "");
    if (cmpVersion(tag, newest.version) <= 0) continue;
    // Same file name pattern as the newest build, with the old version replaced by the new one.
    const oldName = newest.url.split("/").pop();
    const guess = oldName.split(newest.version).join(tag);
    const asset = latest.assets.find((a) => a.name === guess) ?? (latest.assets.length === 1 ? latest.assets[0] : null);
    if (!asset) { notes.push(`${e.id}: hay una versión nueva (${tag}) pero no sé cuál de sus archivos es: ${latest.assets.map((a) => a.name).join(", ") || "ninguno"}`); continue; }
    const got = await hashOf(asset.browser_download_url);
    if (got.status !== 200) { notes.push(`${e.id}: la versión ${tag} no se pudo bajar (${got.status})`); continue; }
    const nb = { ...newest, version: tag, date: latest.published_at.slice(0, 10), changelog: "", url: asset.browser_download_url, sha256: got.sha256, size: got.size };
    // Paths that carried the old version number in them (a folder inside the zip) follow it.
    const swap = (s) => (typeof s === "string" ? s.split(newest.version).join(tag) : s);
    for (const k of ["library", "beside_base", "beside_dir"]) nb[k] = swap(nb[k]);
    for (const k of ["library_only", "beside_exe", "keep"]) if (Array.isArray(nb[k])) nb[k] = nb[k].map(swap);
    proposals.push(`${e.id}: ${newest.version} a ${tag} (${asset.name}, ${got.size} bytes, sha256 ${got.sha256}). Revisa que su zip tenga la misma estructura antes de aceptar.`);
    const target = proposal.mods.find((x) => x.id === e.id);
    target.builds.unshift(nb);
  }
  if (novedades) {
    const known = new Set(c.mods.map((e) => e.page.toLowerCase().replace(/\/$/, "")));
    const queries = ["topic:gta6", "topic:gta-vi", "topic:larpcity", "larpcity mod", "vise luau gta", "kerosene addon gta6", "vicehook gta6", "vodka gta6 mod"];
    const seen = new Set();
    for (const q of queries) {
      const r = await gh(`search/repositories?q=${encodeURIComponent(q)}&sort=updated&per_page=30`).catch(() => null);
      for (const it of r?.items ?? []) {
        const url = it.html_url.toLowerCase();
        if (known.has(url) || seen.has(url) || it.fork || it.archived) continue;
        seen.add(url);
        notes.push(`posible mod nuevo: ${it.html_url} (${it.license?.spdx_id ?? "sin licencia"}, actualizado ${it.updated_at.slice(0, 10)})`);
      }
    }
  }
}

const file = join(here, "catalogo-3.json");
const catalog = JSON.parse(readFileSync(file, "utf8"));
checkOffline(catalog);
const proposal = JSON.parse(JSON.stringify(catalog));
if (online) await checkOnline(catalog, proposal);

const report = [
  `# Revisión de la tienda (${new Date().toISOString().slice(0, 10)})`,
  "",
  `${catalog.mods.length} mods, ${(catalog.packs ?? []).length} packs.`,
  "",
  `## Problemas (${problems.length})`,
  ...(problems.length ? problems.map((p) => `- ${p}`) : ["Ninguno."]),
  "",
  `## Versiones nuevas propuestas (${proposals.length})`,
  ...(proposals.length ? proposals.map((p) => `- ${p}`) : ["Ninguna."]),
  "",
  `## Avisos (${notes.length})`,
  ...(notes.length ? notes.map((p) => `- ${p}`) : ["Ninguno."]),
].join("\n");
console.log(report);
if (opt("--informe")) writeFileSync(opt("--informe"), report);
if (opt("--propuesta") && proposals.length) writeFileSync(opt("--propuesta"), JSON.stringify(proposal, null, 2) + "\n");
process.exit(problems.length ? 1 : 0);
