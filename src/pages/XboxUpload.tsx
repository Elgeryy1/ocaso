import { useEffect, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { api, CloudSlot, errText, FoundSave, SavePlace } from "../api";
import { t } from "../i18n";
import { Button, Field, Notice, Select } from "../ui";

// Beta: one save of a port goes up to a slot that already exists in the account's Xbox cloud
// (xbox.rs `upload`). Every cloud save of the account is downloaded first as the way back.

export function XboxUpload({ places, gamertag, startPlace, running, stage }: { places: SavePlace[]; gamertag: string; startPlace: string; running: boolean; stage: string | null }) {
  const withSaves = places.filter((p) => p.stories > 0);
  const [place, setPlace] = useState(startPlace && withSaves.some((p) => p.id === startPlace) ? startPlace : withSaves[0]?.id ?? "");
  const [saves, setSaves] = useState<FoundSave[]>([]);
  const [save, setSave] = useState("");
  const [slots, setSlots] = useState<CloudSlot[] | null>(null);
  const [slot, setSlot] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error" | "warn"; text: string } | null>(null);

  useEffect(() => {
    if (!place) return;
    api.transferPlaceSaves(place).then((s) => { const st = s.filter((x) => x.story && x.ok); setSaves(st); setSave(st[0]?.id ?? ""); }).catch(() => setSaves([]));
  }, [place]);

  async function loadSlots() {
    setBusy("slots");
    setMsg(null);
    try {
      const r = await api.xboxCloudSlots();
      setSlots(r.slots);
      setSlot((s) => s || r.slots.find((x) => x.name === saves.find((v) => v.id === save)?.name)?.name || r.slots[0]?.name || "");
      if (!r.slots.length) setMsg({ tone: "warn", text: t("La nube de {name} no tiene partidas todavía: entra en el juego con esa cuenta en la Xbox, guarda una vez y vuelve.", { name: r.gamertag }) });
    } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(null); }
  }

  async function upload() {
    const s = saves.find((x) => x.id === save);
    const target = slots?.find((x) => x.name === slot);
    if (!s || !target) return;
    const ok = await ask(
      t("Se sustituye la ranura «{slot}» de la nube de {gamertag} por «{save}».\n\nAntes, Ocaso baja una copia de todas tus partidas de la nube para poder volver atrás.\n\nEn la Xbox, guarda y cierra el juego antes de seguir.", { slot: target.display, gamertag, save: s.title || s.label }),
      { title: t("Subir a la nube de Xbox (beta)"), kind: "warning", okLabel: t("subir"), cancelLabel: t("cancelar") },
    );
    if (!ok) return;
    setBusy("up");
    setMsg(null);
    try { setMsg({ tone: "ok", text: t(await api.xboxUpload(place, save, slot)) }); }
    catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(null); }
  }

  const saveLabel = (v: string) => { const s = saves.find((x) => x.id === v); return !s ? v : s.title.includes(s.label) ? s.title : `${s.label}: ${s.title}`; };

  return (
    <section className="group" aria-labelledby="xup-h">
      <h2 id="xup-h">{t("subir a la nube de Xbox")} <span className="pill">beta</span></h2>
      <p className="group__line">{t("Lleva una partida del PC a tu Xbox. Solo sustituye una ranura que ya tengas en la nube, y antes guarda una copia de todas. Pruébalo primero con un perfil secundario.")}</p>
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {withSaves.length === 0 ? <p className="muted">{t("No hay partidas en tus ports para subir.")}</p> : (
        <div className="stack">
          <Field label={t("de dónde")} htmlFor="xup-place">
            <Select id="xup-place" value={place} options={withSaves.map((p) => p.id)} labels={(v) => withSaves.find((p) => p.id === v)?.label ?? v} onChange={setPlace} disabled={busy !== null} />
          </Field>
          <Field label={t("qué partida")} htmlFor="xup-save">
            <Select id="xup-save" value={save} options={saves.map((s) => s.id)} labels={saveLabel} onChange={setSave} disabled={busy !== null || !saves.length} />
          </Field>
          {slots === null ? (
            <div className="row"><Button onClick={loadSlots} busy={busy === "slots"} disabled={busy !== null}>{t("ver mis ranuras en la nube")}</Button></div>
          ) : slots.length ? (
            <Field label={t("a qué ranura de la nube")} htmlFor="xup-slot">
              <Select id="xup-slot" value={slot} options={slots.map((s) => s.name)} labels={(v) => slots.find((s) => s.name === v)?.display ?? v} onChange={setSlot} disabled={busy !== null} />
            </Field>
          ) : null}
          <div className="row">
            <Button kind="primary" onClick={upload} busy={busy === "up"} disabled={running || busy !== null || !save || !slot}>{t("subir")}</Button>
          </div>
          {busy === "up" && stage ? <p className="muted" role="status">{t(stage)}…</p> : null}
        </div>
      )}
    </section>
  );
}
