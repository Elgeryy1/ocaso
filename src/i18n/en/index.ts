// The English dictionary, one file per part of the app. Each maps the exact Spanish text to English.
import shell from "./shell";
import play from "./play";
import store from "./store";
import setup from "./setup";
import tools from "./tools";
import data from "./data";
import backend, { TEMPLATES } from "./backend";
import backend2, { TEMPLATES as TEMPLATES2 } from "./backend2";

export const EN: Record<string, string> = { ...backend, ...backend2, ...data, ...tools, ...setup, ...store, ...play, ...shell };
export const EN_TEMPLATES: [string, string][] = [...TEMPLATES, ...TEMPLATES2];

