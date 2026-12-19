// The English dictionary, one file per part of the app. Each maps the exact Spanish text to English.
import shell from "./shell";
import play from "./play";
import store from "./store";
import setup from "./setup";
import tools from "./tools";
import data from "./data";
import backend, { TEMPLATES } from "./backend";
import backend2, { TEMPLATES as TEMPLATES2 } from "./backend2";
import vodkaGraphics, { TEMPLATES as TEMPLATES_VG } from "./vodka-graphics";
import vodkaUpdate, { TEMPLATES as TEMPLATES_VU } from "./vodka-update";
import vodkaTools, { TEMPLATES as TEMPLATES_VT } from "./vodka-tools";
import online, { TEMPLATES as TEMPLATES_ON } from "./online";
import xboxUpload, { TEMPLATES as TEMPLATES_XU } from "./xbox-upload";
import fotosNube, { TEMPLATES as TEMPLATES_FN } from "./fotos-nube";

export const EN: Record<string, string> = { ...backend, ...backend2, ...data, ...tools, ...setup, ...store, ...play, ...shell, ...vodkaGraphics, ...vodkaUpdate, ...vodkaTools, ...online, ...xboxUpload, ...fotosNube };
export const EN_TEMPLATES: [string, string][] = [...TEMPLATES, ...TEMPLATES2, ...TEMPLATES_VG, ...TEMPLATES_VU, ...TEMPLATES_VT, ...TEMPLATES_ON, ...TEMPLATES_XU, ...TEMPLATES_FN];

