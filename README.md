<div align="center">

**English** · [Español](README.es.md)

<img src="src/assets/mark.svg" width="112" alt="Ocaso logo: a setting sun" />

# Ocaso

**The launcher for playing GTA VI on PC with LarpCity, VODKA, Darner or ReVIctory, without fighting anything.**

Install it, pick your game and press play. Ocaso takes care of the rest.

[![Latest version](https://img.shields.io/github/v/release/Elgeryy1/ocaso?label=version&color=f97316)](https://github.com/Elgeryy1/ocaso/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Elgeryy1/ocaso/total?label=downloads&color=ec4899)](https://github.com/Elgeryy1/ocaso/releases)
[![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-7c3aed)](#requirements)
[![MIT licence](https://img.shields.io/badge/licence-MIT-64748b)](LICENSE)

### [⬇ Download Ocaso for Windows](https://github.com/Elgeryy1/ocaso/releases/latest)

<img src="docs/capturas/en/jugar.png" width="900" alt="Ocaso's main screen: play button, last save, sandbox and online" />

</div>

---

## Get started in 3 steps

1. **Download** `Ocaso_x.y.z_x64-setup.exe` from the [latest version](https://github.com/Elgeryy1/ocaso/releases/latest) and open it.
2. **Follow the setup assistant.** It finds or installs LarpCity, finds your game folder, looks at your graphics card and leaves the settings that suit it best.
3. **Press play.** From then on, Ocaso updates itself.

> [!IMPORTANT]
> You need **your own copy of the game**. Ocaso doesn't include it or download it.

Ocaso speaks **English and Spanish**: it picks your Windows language the first time, and you can change it in “settings”.

## What it does

| What | How |
|---|---|
| 🎮 **Play without hassle** | One big button, your last save in sight and everything else hidden until you need it. **Easy mode** shows only what you need; **expert mode** shows everything: graphics option by option, controls, mods, saves, performance and diagnostics. |
| 💾 **Bring your save** | Carry on on PC where you left off on **Xbox**, **PS5** or another port. [How](#bring-your-save), below. |
| ☁️ **Take it back to Xbox** *(beta)* | Upload a PC save to your Xbox cloud, to its same slot: you see what is in the cloud before anything is replaced, Ocaso keeps a copy of what was there and you can undo the last upload. |
| 🛒 **Mod store** | 51 open-source mods by category, each with its own page, plus search, favorites and ready-made packs (Vanilla Plus, Realism, Cinematic…). It only shows the ones that work with your port, downloads each from its own GitHub, checks its SHA-256, installs what it needs first, warns you about mods that don't work together and lets you go back to an older version. Removing them is just as easy, and cheat menus never load online. The catalogue and its rules are in [`tienda/`](tienda/). |
| 🧯 **If the game closes, it tells you why** | One sentence saying what happened (the graphics card stopped responding, memory ran out, a Windows component is missing, a mod…) and the buttons to fix it, starting with **play without mods**, without uninstalling anything. |
| 🧩 **The best ports, one click away** | LarpCity, VODKA, Darner and ReVIctory download from inside the app, with their latest version read on the spot from wherever each one publishes now (GitHub or its new forge). The setup assistant offers VODKA with an NVIDIA card and LarpCity with any other. |
| 📊 **Which one runs best on your PC?** | The benchmark measures fps, 1 % lows, frame times, VRAM and temperatures, and ranks the ports from smoothest to roughest. |
| 🌐 **Online** | Play on community servers with [VI:MP](https://github.com/VI-MP/VI-MP) or [AmericasM](https://github.com/Vonsek/AmericasM), whichever you pick. Ocaso downloads its stable version from its GitHub (checking its SHA-256), tells it which port you play with, hands it your shader cache and only loads your mods ticked for online, never a cheat menu. The server list is its own launcher's. |
| 🔋 **Laptop mode** | On battery it plays with the performance profile as Series S; plugged in, your settings come back. It warns you if the graphics card goes over 87 °C, and before you play it tells you if Windows has the laptop on power saving or the graphics card capped in watts. |
| 🎚️ **Tuning after each game** | With VODKA, Ocaso looks at how it went (fps, hitches, video memory) and, when two games in a row say the same, proposes one change: apply it, undo it or tell it never to propose it again. |
| 📸 **Your photos and your copies** | A gallery of your Photo Mode shots, and copies of your saves also in OneDrive or the folder you choose. |
| 💬 **Discord** | Shows “Grand Theft Auto VI” with its logo, the mode and “in Ocaso”, plus a button for your friends to download Ocaso. |
| 🛟 **Help that fixes things** | “It runs slow”, “it looks blurry”, “my friend can't join”… each problem explained and, where possible, with a button that fixes it. |
| 🕹️ **Console mode** | Optional: a separate Windows account that boots straight into Ocaso, full screen and with a controller. |

## How it looks

| | |
|---|---|
| <img src="docs/capturas/en/tienda.png" alt="The store: categories, search and mods" /> | <img src="docs/capturas/en/cierre.png" alt="When the game closes on its own, Ocaso explains why" /> |
| **The store**: 51 mods by category, packs and mod pages | **If the game closes on its own**, it tells you why |
| <img src="docs/capturas/en/traer.png" alt="Bring a save from Xbox, PS5 or another port" /> | <img src="docs/capturas/en/ajustes.png" alt="Settings: language, easy or expert mode and update channel" /> |
| **Bring your save** from Xbox, PS5 or another port | **Settings**: language, easy or expert mode, stable or beta version |

## The ports

Ocaso only brings in projects whose downloads can be checked. Every file is verified against a SHA-256 before it's used: the one GitHub publishes, the release's `SHA256SUMS.txt`, the line in its notes (Darner) or, for ReVIctory, the one GitHub published before taking it down. Without one, nothing is installed.

On 15 December 2026 GitHub blocked LarpCity, Darner and ReVIctory (HTTP 451) after a legal claim from Take-Two. Ocaso downloads them from where they live now, and if a source doesn't answer it tries the next one:

<img src="docs/capturas/en/ports.png" width="820" alt="Ports page: the ones you have and the ones you can install" />

| Port | How Ocaso handles it | Who it's for |
|---|---|---|
| [**VODKA**](https://github.com/skuza-oss/vodka) ([mirror](https://git.gtahub.st/skuza/vodka)) | A version of LarpCity built for more fps. Downloads it (checked against its SHA-256), installs it separately, fetches what it needs (Direct3D 12, SDL3, DLSS, FSR and Streamline, each file checked) and you play it from “play”, without its own program. Its saves and cache live in its own folder: neither the game nor your LarpCity are touched. | **Recommended: the one that runs best.** NVIDIA RTX graphics cards. |
| [**LarpCity**](https://git.larpcity.xyz/larpcity/larp) ([copy](https://git.gtahub.st/github/git.larpcity.xyz--larpcity--larp)) | Installs and sets it up by itself, without `configure.cmd`, in the build for your graphics card (NVIDIA, AMD or Intel Arc): finds your game and checks it's complete, and prepares the NVIDIA driver. Then it fully manages it: graphics, controls, mods, saves and online. | The original and the most used. AMD or Intel graphics cards. |
| [**Darner**](https://git.gtahub.st/TrustNo1/Darner) | A single `darner.exe`, from its author's new home: installs it separately, opens it with your game and keeps it up to date. You tune it from its own menu. Since v2026.12.17.01 it no longer includes DLSS 5. | Anyone who wants to try an alternative. |
| [**ReVIctory**](https://git.gtahub.st/github/ReTerryDavis--ReVIctory) | **No updates**: its author hasn't published it again. Ocaso installs its last version (v0.10.0) from a frozen copy, only if it matches the SHA-256 GitHub published. Opens it with your game; you tune it from its own menu. | Mostly AMD graphics cards. |

You can have several at once. Removing one from the list never deletes its folder, and when updating, the previous version is kept as `.bak`.

## Bring your save

| From | What you need | What Ocaso does |
|---|---|---|
| **Xbox Series** | Nothing to install. You sign in with your Xbox account on Microsoft's page, which opens inside Ocaso and only asks for a code. | Downloads your save from the cloud by itself, read-only: nothing changes on your Xbox. |
| **PS5** *(in testing)* | Your **decrypted** save (`PPSA38500_saves_dec.zip`): garlicsaves.com opens inside Ocaso, or Garlic Save Manager if your PS5 is jailbroken. | Converts it by itself, with no other programs, and checks that the converted save is identical to the one on your PS5 before bringing it over. |
| **Another port on this PC** | Nothing: LarpCity, VODKA, Darner, ReVIctory, VIctory and Mandy are found automatically. | Single saves, or “move everything” with profile and settings included. |
| **A folder or a zip** | Any copy: another PC, an “EXPORT SAVE”, a cloud download. | Reads it however it was saved. |

Ocaso **doesn't decrypt or change** your save. It checks its two parts belong together, backs up what you had first and reads it back after writing it. If something fails, nothing is left half done, and any backup can be restored with “go back to this one”.

## Your stuff is safe

- ✅ **The shader and pipeline cache is never touched.** Never deleted, never moved.
- ✅ **A backup before every change.** Saves before playing, and every config file before editing it.
- ✅ **Your controls and settings are respected.** Laptop mode keeps yours and gives them back.
- ✅ **Windows is left alone.** It doesn't turn off Defender or any protection, and doesn't touch the game's.
- ✅ **No cheating.** There's nothing that gives an advantage in multiplayer.
- ✅ **Signed updates.** Ocaso only installs versions signed with this project's key.
- ✅ **Your privacy.** Ocaso doesn't collect or send anything about you: no telemetry, no analytics, no accounts. It only connects to GitHub (updates, ports and mods), to NuGet (parts VODKA needs), to Microsoft and Xbox Live only if you sign in to bring or upload an Xbox save, to garlicsaves.com only in the PS5 step and to your Discord on your own PC. The online multiplayer mods connect to their servers on their own.

## What it is and what it isn't

Ocaso is a community project, **not affiliated with Rockstar Games or Take-Two Interactive**. It doesn't include, download or share the game or its files: it works with the copy you already have. The ports and mods are separate projects by their own people, with their own licences; Ocaso only downloads them from their own GitHub and installs them for you. It's for **story mode and community online**: it doesn't and won't have cheats for online play.

<details>
<summary><b>How does it update itself?</b></summary>

When it opens, Ocaso reads `latest.json` from the [latest version](https://github.com/Elgeryy1/ocaso/releases/latest). If there's a newer one, it tells you. When you press “update”, it downloads the installer and checks its signature with the public key it carries before installing it. In “settings” you can choose the stable or the beta channel.

</details>

<details>
<summary><b>Windows says “Windows protected your PC”</b></summary>

The installer doesn't have a Microsoft certificate yet, so SmartScreen warns you the first time. Click **More info → Run anyway**.

If you'd rather check it first:

1. Every version publishes the **SHA-256** of its installer in its notes. Compare it with yours in PowerShell:

   ```powershell
   Get-FileHash "$env:USERPROFILE\Downloads\Ocaso_3.0.0_x64-setup.exe"
   ```

2. Upload it to [VirusTotal](https://www.virustotal.com) for a second opinion.
3. The code is here, and every version is built from it.

</details>

<details>
<summary><b>What happened to two-player co-op?</b></summary>

It's gone: “online” replaces it, with VI:MP and AmericasM, which have servers for many more people, update themselves and have a licence to use them. Ocaso downloads them from their own GitHub; it copies none of their code. Your old co-op saves are still in your port's `data-coop` folder.

</details>

<details>
<summary><b>Discord shows nothing</b></summary>

You need the **Discord desktop app** open; it doesn't work in the browser. Then, in Ocaso, Settings → Discord → “show on Discord which game I'm playing”.

</details>

## Requirements

- 64-bit Windows 10 or 11.
- Your copy of the game.
- Whatever the port you choose needs: each one explains it on its page.

## For developers

Built with [Tauri 2](https://tauri.app), React and Rust. The interface is written in Spanish and translated through `src/i18n.ts`; the English lives in `src/i18n/en/`.

```powershell
npm install
npm run dev          # the interface in the browser, with sample data
npx tauri dev        # the real app
```

Publishing a version needs the private update key, which isn't in the repository.

## Thanks to

[LarpCity](https://git.larpcity.xyz/larpcity/larp), [VODKA](https://github.com/skuza-oss/vodka), [Darner](https://git.gtahub.st/TrustNo1/Darner), ReVIctory (by ReTerryDavis), [VI:MP](https://github.com/VI-MP/VI-MP) (GPL-3.0), [AmericasM](https://github.com/Vonsek/AmericasM) (AGPL-3.0), [xbox-cloud-save-downloader](https://github.com/ardax12/xbox-cloud-save-downloader) (how the Xbox cloud is downloaded), [Save Garage](https://github.com/NotHGM/save-garage), [gta6-ps5-to-victory](https://github.com/Noamb15/gta6-ps5-to-victory) (how the PS5 save is converted; MIT), [GTA 6 Save to Anything](https://github.com/Noamb15/gta6-save-to-anything) (how the Xbox app signs uploads to the cloud; MIT), [GTA-6-Save-decrypt](https://github.com/alfizari/GTA-6-Save-decrypt) (where the keys are read from, without copying them here) and [PresentMon](https://github.com/GameTechDev/PresentMon); in the store, every mod's author, credited on its page. Ocaso just brings them together and makes them easy; the credit for each one belongs to its people.

## Licence

MIT, see [LICENSE](LICENSE). PresentMon is included to measure fps and belongs to Intel, under the MIT licence (`src-tauri/resources/presentmon/LICENSE.txt`). LarpCity, the other ports, the store's mods and the online multiplayer mods are separate projects with their own terms.
