# Driving Raven with AI agents

This file is for agents that use Raven (Claude, DeepSeek, Codex). Raven has two parts:

- **The window** (`RavenStudio.exe`, built on FilmCraft): tabs in the title bar (Library, Video, Audio, Downloader, Images,
  Disk) and an assistant panel on the right. The Video tab is the editor (timeline, keyframes, effects, transitions, color).
  The interface is in English with Turkish as the second language, picked from the Windows display language.
- **The command line** (`raven.exe`): match-video scenes, checks, downloading, image and audio tools. It lets an agent work
  without looking at frames.

Rule of thumb: use the text tools first and look at a picture once, at the end. Looking at frames is expensive; check output
is cheap.

## Command line (raven)

Command and option names are Turkish words; they are listed here with what they do.

| Job | Command |
|---|---|
| Check a scenario without building it (lists every problem at once) | `raven kur --kontrol senaryo.json` |
| Apply the suggested position and size fixes | `raven kur --duzelt senaryo.json` (writes `<name>.duzeltilmis.json`) |
| Build the whole video from a scenario | `raven kur senaryo.json --proje <path.raven.json> [--sahne k1,c6]` |
| Layout and rule check | `raven denetle <project> --derin --yerlesim` |
| A drawing's foot point and cut edges | `raven poz <file or folder>` |
| One frame / a strip of frames | `raven kare <project> <s>`, `raven serit <project> <a> <b> --adet 8` |
| Loudness rules (commentator at most 3 dB under the music) | `raven ses-olc <project>` |
| MP4 export | `raven aktar <project>` |
| Download | `raven indir <url> [--mp4\|--mp3] [--aralik 1:20-2:05]`, `raven indir --bilgi <url>` |
| Images | `raven gorsel sikistir\|donustur\|anahtarla\|kes ...` (compress, convert, key out, cut sheet) |
| Audio | `raven ses bilgi\|kes\|normallestir\|donustur\|konusma\|dalga ...` |
| Transcription | `raven altyazi <file> --srt --json [--ipucu "player names"] [--konusma-algilama kapali]` |
| Disk | `raven disk tara\|onbellek\|kopya ...` (deletes only to the Recycle Bin, and only with `--uygula`) |
| Run another agent | `raven yz <claude\|codex\|deepseek> "message" [--klasor <path>] [--sure 600] [--adim 40]` |
| MCP server (19 tools) | `raven mcp` |

Scenes are written semantically (who, pose, place; for goal scenes the shooter, result, direction; for pitch scenes a list of
events such as pass, cross, header, shot, save, goal). Pixel positions are not written by hand. Check lines say how to fix the
problem ("move the layer 40 px left", "pose 'ucuyor' does not exist, available: ..."). A sample scenario is in the RavenStudio
repository under `ornekler/mac/senaryo.json`.

## The window (FilmCraft commands)

- `filmcraft-cli commands` and `filmcraft-cli describe <command>`: more than 790 commands (editing, effects, transitions, export).
- Headless: `filmcraft-cli --project x.fcproj exec <command> <json>`, `... export out.mp4 --start 0 --end 3`.
- Driving the open window: `filmcraft-cli mcp` (live mode). The user has to turn on Settings > AI integrations > "Let AI agents
  use this window". An agent never turns this on by itself.
- Putting a Raven scene on the timeline as a clip: `file.newRavenScene {"path": "<project>.raven.json"}`, then `timeline.place`.
  An effect on the clip: `effects.apply {"clips":[id],"effect":"Gaussian Blur"}`. The clip refreshes when the project file changes.
- Raven tabs: `window.raven.tab.<library|video|audio|downloader|images|disk>`, `window.raven.assistant.toggle`.

## Match video flow (few tokens)

`hazirla.py` downloads the clips, transcribes the commentator and writes `olaylar.md` (events). A strong model writes the story
and the lyrics. A cheaper model turns the scene list into `senaryo.json`. Then `kur --kontrol`, `kur`, `denetle`, and one look
at a strip of frames before export.
