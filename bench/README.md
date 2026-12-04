# Reference audio set and `parsel-bench`

How Parsel measures transcription quality and latency the same way every time (#18, #28). This runs by hand on the reference machine, before every release and whenever the Motore changes. It does not run in CI.

## The set

`clips/` holds the texts only:

- `it-01` … `it-10`: Italian.
- `en-01` … `en-10`: English.
- `mix-01` … `mix-10`: Italian with English technical terms. `<id>.terms.txt` lists the terms, one per line.

Each `<id>.txt` is the sentence to read, and also the reference transcript. Three edge cases have no text: `edge-silence` (5 s of silence), `edge-short` (0.3 s, under the 0.5 s minimum) and `edge-noise` (8 s of background noise, no speech). Parsel must insert nothing for any of them.

The recordings are personal voice data, so they stay **out of the repo**, in the folder named by `PARSEL_AUDIO_SET`, as `<id>.wav` (16 kHz mono, 16-bit).

## Recording

```sh
PARSEL_AUDIO_SET=/path/outside/the/repo cargo run --release -p parsel-bench -- record
```

It shows each sentence, records from the system's default microphone through the app's own capture code, and saves the WAV. Enter starts and stops a recording; the edge cases stop by themselves. Afterwards you can keep the clip, redo it or skip it. Run it again to record only what is missing, or name ids to record those again (`record mix-03 en-07`).

Read at your normal pace, as when dictating, with the microphone and gain you use every day. It warns when the app would discard a clip (too short or too quiet) or when the input clips.

## Running

```sh
PARSEL_AUDIO_SET=/path/outside/the/repo cargo run --release -p parsel-bench
```

By default it runs every model downloaded by the app (`app_local_data_dir/models`) on every GPU backend that loads (on Windows: CUDA and Vulkan). To narrow it down:

```sh
cargo run --release -p parsel-bench -- --model "turbo Q8_0" --backend cuda
```

Other options: `--models-dir <dir>` and `--machine <name>`, which is used in the report's file name and defaults to the host name. Without `PARSEL_AUDIO_SET`, it says the benchmarks were skipped and exits successfully.

For each model and backend:

- **Gate.** A clip first goes through the same check as a Dettatura (too short, silence). A spoken clip the app would discard counts as an empty transcript.
- **Latency.** The time from "audio complete" to "text ready": one transcription, with the Inserimento excluded. Each clip gets 1 warm-up run and 3 timed runs. The report gives the median and p95, over all clips and over the clips up to 15 s.
- **WER.** Word error rate after normalization: lower case, every character that is not a letter or a digit turned into a space, spaces collapsed. Each group's WER adds up the edits and words of its clips.
- **Term hit-rate** on the `mix-` clips. A term counts when its normalized words appear in a row in the transcript: "Pull Request" matches "pull request", "use effect" does not match `useEffect`.
- **Language.** Every clip runs with the language set to "Automatica", the app's default. The `mix-` clips also run with "Italiano".

The console shows every transcript. The report, `results/<date>-<machine>.md`, keeps only numbers: commit them.

## Reading the results

- **Criterion:** p95 < 2 s on the clips up to 15 s, with turbo Q8_0 on CUDA. Vulkan is reported, but it does not block.
- There is no fixed quality threshold: the first run is the **baseline**. Compared with it, a rise of more than 2 points of WER or a drop of more than 10 points of term hit-rate is a regression.
