# parsel-bench: 2026-12-04, DESKTOP-EVJ96VA

- Commit: `05c38f6`
- Device: CUDA0 [cuda] NVIDIA GeForce GTX 1080
- Device: Vulkan0 [vulkan] NVIDIA GeForce GTX 1080
- Device: CPU [cpu] AMD Ryzen 7 5800X 8-Core Processor             
- Clips: 33 recorded
- Method: 1 warm-up and 3 timed runs per clip. Latency is one transcription, from "audio complete" to "text ready". WER and terms after normalization (lower case, punctuation removed, spaces collapsed). A clip the app would discard (too short, silence) counts as an empty transcript.

## Criterion

p95 < 2 s on the clips up to 15 s, turbo Q8_0 on CUDA, Automatica: **PASS**, p95 445 ms over 90 runs.

## Summary (Automatica)

| Model | Backend | Load | WER it | WER en | WER mix | Terms mix | Median | p95 | p95 ≤ 15 s |
|---|---|--:|--:|--:|--:|--:|--:|--:|--:|
| turbo Q8_0 | cuda | 662 ms | 0.9 % | 9.3 % | 4.4 % | 39/42 (93 %) | 412 ms | 445 ms | 445 ms |
| turbo Q8_0 | vulkan | 950 ms | 0.9 % | 9.3 % | 4.4 % | 39/42 (93 %) | 938 ms | 962 ms | 962 ms |
| base Q5_K_M | cuda | 270 ms | 16.8 % | 14.2 % | 28.1 % | 24/42 (57 %) | 97 ms | 127 ms | 127 ms |
| base Q5_K_M | vulkan | 92 ms | 14.5 % | 12.4 % | 27.1 % | 25/42 (60 %) | 146 ms | 182 ms | 182 ms |

## Mixed clips: Automatica vs Italiano

| Model | Backend | WER Automatica | WER Italiano | Terms Automatica | Terms Italiano |
|---|---|--:|--:|--:|--:|
| turbo Q8_0 | cuda | 4.4 % | 4.4 % | 39/42 (93 %) | 39/42 (93 %) |
| turbo Q8_0 | vulkan | 4.4 % | 4.4 % | 39/42 (93 %) | 39/42 (93 %) |
| base Q5_K_M | cuda | 28.1 % | 28.1 % | 24/42 (57 %) | 24/42 (57 %) |
| base Q5_K_M | vulkan | 27.1 % | 27.1 % | 25/42 (60 %) | 25/42 (60 %) |

## Edge cases

| Clip | Model | Backend | Result |
|---|---|---|---|
| edge-silence | turbo Q8_0 | cuda | ok: discarded as silence |
| edge-short | turbo Q8_0 | cuda | ok: discarded as too short |
| edge-noise | turbo Q8_0 | cuda | ok: discarded as silence |
| edge-silence | turbo Q8_0 | vulkan | ok: discarded as silence |
| edge-short | turbo Q8_0 | vulkan | ok: discarded as too short |
| edge-noise | turbo Q8_0 | vulkan | ok: discarded as silence |
| edge-silence | base Q5_K_M | cuda | ok: discarded as silence |
| edge-short | base Q5_K_M | cuda | ok: discarded as too short |
| edge-noise | base Q5_K_M | cuda | ok: discarded as silence |
| edge-silence | base Q5_K_M | vulkan | ok: discarded as silence |
| edge-short | base Q5_K_M | vulkan | ok: discarded as too short |
| edge-noise | base Q5_K_M | vulkan | ok: discarded as silence |

## Per clip

### turbo Q8_0, cuda, Automatica

| Clip | Audio | WER | Terms | Median | Max |
|---|--:|--:|--:|--:|--:|
| en-01 | 11.5 s | 0.0 % | — | 393 ms | 399 ms |
| en-02 | 10.3 s | 4.8 % | — | 392 ms | 393 ms |
| en-03 | 10.7 s | 0.0 % | — | 407 ms | 407 ms |
| en-04 | 8.7 s | 0.0 % | — | 383 ms | 390 ms |
| en-05 | 9.9 s | 0.0 % | — | 386 ms | 391 ms |
| en-06 | 7.5 s | 100.0 % | — | 427 ms | 428 ms |
| en-07 | 8.8 s | 0.0 % | — | 396 ms | 402 ms |
| en-08 | 10.1 s | 0.0 % | — | 393 ms | 393 ms |
| en-09 | 12.5 s | 0.0 % | — | 412 ms | 417 ms |
| en-10 | 8.8 s | 0.0 % | — | 398 ms | 399 ms |
| it-01 | 7.3 s | 0.0 % | — | 409 ms | 409 ms |
| it-02 | 7.9 s | 4.8 % | — | 422 ms | 490 ms |
| it-03 | 7.5 s | 0.0 % | — | 419 ms | 420 ms |
| it-04 | 8.9 s | 0.0 % | — | 455 ms | 488 ms |
| it-05 | 5.9 s | 5.9 % | — | 405 ms | 406 ms |
| it-06 | 11.0 s | 0.0 % | — | 442 ms | 453 ms |
| it-07 | 10.1 s | 0.0 % | — | 421 ms | 421 ms |
| it-08 | 7.5 s | 0.0 % | — | 423 ms | 424 ms |
| it-09 | 8.6 s | 0.0 % | — | 422 ms | 422 ms |
| it-10 | 8.2 s | 0.0 % | — | 430 ms | 430 ms |
| mix-01 | 7.8 s | 5.6 % | 3/3 | 397 ms | 399 ms |
| mix-02 | 9.8 s | 9.5 % | 2/3 | 412 ms | 412 ms |
| mix-03 | 10.2 s | 0.0 % | 4/4 | 417 ms | 418 ms |
| mix-04 | 8.7 s | 5.0 % | 3/3 | 412 ms | 414 ms |
| mix-05 | 11.0 s | 0.0 % | 4/4 | 402 ms | 402 ms |
| mix-06 | 7.8 s | 0.0 % | 5/5 | 411 ms | 413 ms |
| mix-07 | 10.3 s | 5.0 % | 4/4 | 400 ms | 401 ms |
| mix-08 | 10.6 s | 0.0 % | 5/5 | 423 ms | 434 ms |
| mix-09 | 9.3 s | 10.0 % | 4/5 | 412 ms | 413 ms |
| mix-10 | 11.6 s | 9.5 % | 5/6 | 426 ms | 432 ms |
| edge-silence | 5.0 s | — | — | — | — |
| edge-short | 0.3 s | — | — | — | — |
| edge-noise | 8.0 s | — | — | — | — |

### turbo Q8_0, cuda, Italiano

| Clip | Audio | WER | Terms | Median | Max |
|---|--:|--:|--:|--:|--:|
| mix-01 | 7.8 s | 5.6 % | 3/3 | 388 ms | 388 ms |
| mix-02 | 9.8 s | 9.5 % | 2/3 | 398 ms | 404 ms |
| mix-03 | 10.2 s | 0.0 % | 4/4 | 406 ms | 407 ms |
| mix-04 | 8.7 s | 5.0 % | 3/3 | 404 ms | 406 ms |
| mix-05 | 11.0 s | 0.0 % | 4/4 | 390 ms | 391 ms |
| mix-06 | 7.8 s | 0.0 % | 5/5 | 400 ms | 400 ms |
| mix-07 | 10.3 s | 5.0 % | 4/4 | 389 ms | 390 ms |
| mix-08 | 10.6 s | 0.0 % | 5/5 | 408 ms | 412 ms |
| mix-09 | 9.3 s | 10.0 % | 4/5 | 401 ms | 405 ms |
| mix-10 | 11.6 s | 9.5 % | 5/6 | 409 ms | 409 ms |

### turbo Q8_0, vulkan, Automatica

| Clip | Audio | WER | Terms | Median | Max |
|---|--:|--:|--:|--:|--:|
| en-01 | 11.5 s | 0.0 % | — | 926 ms | 926 ms |
| en-02 | 10.3 s | 4.8 % | — | 923 ms | 923 ms |
| en-03 | 10.7 s | 0.0 % | — | 934 ms | 939 ms |
| en-04 | 8.7 s | 0.0 % | — | 914 ms | 916 ms |
| en-05 | 9.9 s | 0.0 % | — | 916 ms | 917 ms |
| en-06 | 7.5 s | 100.0 % | — | 936 ms | 940 ms |
| en-07 | 8.8 s | 0.0 % | — | 921 ms | 924 ms |
| en-08 | 10.1 s | 0.0 % | — | 918 ms | 920 ms |
| en-09 | 12.5 s | 0.0 % | — | 942 ms | 943 ms |
| en-10 | 8.8 s | 0.0 % | — | 924 ms | 926 ms |
| it-01 | 7.3 s | 0.0 % | — | 937 ms | 937 ms |
| it-02 | 7.9 s | 4.8 % | — | 950 ms | 951 ms |
| it-03 | 7.5 s | 0.0 % | — | 944 ms | 946 ms |
| it-04 | 8.9 s | 0.0 % | — | 946 ms | 991 ms |
| it-05 | 5.9 s | 5.9 % | — | 935 ms | 939 ms |
| it-06 | 11.0 s | 0.0 % | — | 964 ms | 965 ms |
| it-07 | 10.1 s | 0.0 % | — | 951 ms | 951 ms |
| it-08 | 7.5 s | 0.0 % | — | 951 ms | 955 ms |
| it-09 | 8.6 s | 0.0 % | — | 949 ms | 950 ms |
| it-10 | 8.2 s | 0.0 % | — | 961 ms | 963 ms |
| mix-01 | 7.8 s | 5.6 % | 3/3 | 926 ms | 927 ms |
| mix-02 | 9.8 s | 9.5 % | 2/3 | 937 ms | 937 ms |
| mix-03 | 10.2 s | 0.0 % | 4/4 | 945 ms | 945 ms |
| mix-04 | 8.7 s | 5.0 % | 3/3 | 939 ms | 943 ms |
| mix-05 | 11.0 s | 0.0 % | 4/4 | 927 ms | 929 ms |
| mix-06 | 7.8 s | 0.0 % | 5/5 | 939 ms | 940 ms |
| mix-07 | 10.3 s | 5.0 % | 4/4 | 927 ms | 927 ms |
| mix-08 | 10.6 s | 0.0 % | 5/5 | 946 ms | 949 ms |
| mix-09 | 9.3 s | 10.0 % | 4/5 | 936 ms | 940 ms |
| mix-10 | 11.6 s | 9.5 % | 5/6 | 941 ms | 942 ms |
| edge-silence | 5.0 s | — | — | — | — |
| edge-short | 0.3 s | — | — | — | — |
| edge-noise | 8.0 s | — | — | — | — |

### turbo Q8_0, vulkan, Italiano

| Clip | Audio | WER | Terms | Median | Max |
|---|--:|--:|--:|--:|--:|
| mix-01 | 7.8 s | 5.6 % | 3/3 | 909 ms | 909 ms |
| mix-02 | 9.8 s | 9.5 % | 2/3 | 918 ms | 921 ms |
| mix-03 | 10.2 s | 0.0 % | 4/4 | 924 ms | 929 ms |
| mix-04 | 8.7 s | 5.0 % | 3/3 | 921 ms | 923 ms |
| mix-05 | 11.0 s | 0.0 % | 4/4 | 912 ms | 912 ms |
| mix-06 | 7.8 s | 0.0 % | 5/5 | 921 ms | 923 ms |
| mix-07 | 10.3 s | 5.0 % | 4/4 | 910 ms | 911 ms |
| mix-08 | 10.6 s | 0.0 % | 5/5 | 932 ms | 933 ms |
| mix-09 | 9.3 s | 10.0 % | 4/5 | 923 ms | 924 ms |
| mix-10 | 11.6 s | 9.5 % | 5/6 | 929 ms | 929 ms |

### base Q5_K_M, cuda, Automatica

| Clip | Audio | WER | Terms | Median | Max |
|---|--:|--:|--:|--:|--:|
| en-01 | 11.5 s | 0.0 % | — | 88 ms | 88 ms |
| en-02 | 10.3 s | 4.8 % | — | 87 ms | 87 ms |
| en-03 | 10.7 s | 0.0 % | — | 93 ms | 109 ms |
| en-04 | 8.7 s | 0.0 % | — | 76 ms | 79 ms |
| en-05 | 9.9 s | 10.5 % | — | 76 ms | 80 ms |
| en-06 | 7.5 s | 0.0 % | — | 82 ms | 82 ms |
| en-07 | 8.8 s | 0.0 % | — | 82 ms | 82 ms |
| en-08 | 10.1 s | 0.0 % | — | 83 ms | 86 ms |
| en-09 | 12.5 s | 6.9 % | — | 109 ms | 111 ms |
| en-10 | 8.8 s | 117.4 % | — | 1345 ms | 1763 ms |
| it-01 | 7.3 s | 10.5 % | — | 106 ms | 108 ms |
| it-02 | 7.9 s | 19.0 % | — | 103 ms | 114 ms |
| it-03 | 7.5 s | 10.0 % | — | 95 ms | 99 ms |
| it-04 | 8.9 s | 0.0 % | — | 101 ms | 102 ms |
| it-05 | 5.9 s | 41.2 % | — | 96 ms | 102 ms |
| it-06 | 11.0 s | 7.1 % | — | 127 ms | 133 ms |
| it-07 | 10.1 s | 18.2 % | — | 107 ms | 109 ms |
| it-08 | 7.5 s | 21.1 % | — | 100 ms | 102 ms |
| it-09 | 8.6 s | 25.0 % | — | 106 ms | 106 ms |
| it-10 | 8.2 s | 23.8 % | — | 110 ms | 112 ms |
| mix-01 | 7.8 s | 5.6 % | 3/3 | 89 ms | 89 ms |
| mix-02 | 9.8 s | 42.9 % | 1/3 | 92 ms | 94 ms |
| mix-03 | 10.2 s | 38.1 % | 2/4 | 97 ms | 101 ms |
| mix-04 | 8.7 s | 45.0 % | 2/3 | 96 ms | 98 ms |
| mix-05 | 11.0 s | 10.5 % | 3/4 | 95 ms | 97 ms |
| mix-06 | 7.8 s | 25.0 % | 4/5 | 94 ms | 97 ms |
| mix-07 | 10.3 s | 30.0 % | 1/4 | 101 ms | 104 ms |
| mix-08 | 10.6 s | 34.8 % | 1/5 | 107 ms | 109 ms |
| mix-09 | 9.3 s | 35.0 % | 2/5 | 106 ms | 107 ms |
| mix-10 | 11.6 s | 9.5 % | 5/6 | 96 ms | 96 ms |
| edge-silence | 5.0 s | — | — | — | — |
| edge-short | 0.3 s | — | — | — | — |
| edge-noise | 8.0 s | — | — | — | — |

### base Q5_K_M, cuda, Italiano

| Clip | Audio | WER | Terms | Median | Max |
|---|--:|--:|--:|--:|--:|
| mix-01 | 7.8 s | 5.6 % | 3/3 | 85 ms | 93 ms |
| mix-02 | 9.8 s | 42.9 % | 1/3 | 86 ms | 89 ms |
| mix-03 | 10.2 s | 38.1 % | 2/4 | 88 ms | 90 ms |
| mix-04 | 8.7 s | 45.0 % | 2/3 | 89 ms | 90 ms |
| mix-05 | 11.0 s | 10.5 % | 3/4 | 91 ms | 100 ms |
| mix-06 | 7.8 s | 25.0 % | 4/5 | 89 ms | 90 ms |
| mix-07 | 10.3 s | 30.0 % | 1/4 | 96 ms | 99 ms |
| mix-08 | 10.6 s | 34.8 % | 1/5 | 95 ms | 99 ms |
| mix-09 | 9.3 s | 35.0 % | 2/5 | 94 ms | 97 ms |
| mix-10 | 11.6 s | 9.5 % | 5/6 | 90 ms | 96 ms |

### base Q5_K_M, vulkan, Automatica

| Clip | Audio | WER | Terms | Median | Max |
|---|--:|--:|--:|--:|--:|
| en-01 | 11.5 s | 0.0 % | — | 136 ms | 137 ms |
| en-02 | 10.3 s | 4.8 % | — | 134 ms | 137 ms |
| en-03 | 10.7 s | 0.0 % | — | 142 ms | 146 ms |
| en-04 | 8.7 s | 0.0 % | — | 125 ms | 127 ms |
| en-05 | 9.9 s | 10.5 % | — | 126 ms | 126 ms |
| en-06 | 7.5 s | 0.0 % | — | 128 ms | 129 ms |
| en-07 | 8.8 s | 0.0 % | — | 134 ms | 134 ms |
| en-08 | 10.1 s | 0.0 % | — | 130 ms | 133 ms |
| en-09 | 12.5 s | 6.9 % | — | 157 ms | 159 ms |
| en-10 | 8.8 s | 100.0 % | — | 1440 ms | 1537 ms |
| it-01 | 7.3 s | 10.5 % | — | 147 ms | 148 ms |
| it-02 | 7.9 s | 19.0 % | — | 157 ms | 158 ms |
| it-03 | 7.5 s | 10.0 % | — | 148 ms | 148 ms |
| it-04 | 8.9 s | 0.0 % | — | 149 ms | 150 ms |
| it-05 | 5.9 s | 41.2 % | — | 143 ms | 144 ms |
| it-06 | 11.0 s | 7.1 % | — | 182 ms | 182 ms |
| it-07 | 10.1 s | 18.2 % | — | 159 ms | 159 ms |
| it-08 | 7.5 s | 21.1 % | — | 154 ms | 155 ms |
| it-09 | 8.6 s | 8.3 % | — | 149 ms | 153 ms |
| it-10 | 8.2 s | 19.0 % | — | 167 ms | 168 ms |
| mix-01 | 7.8 s | 5.6 % | 3/3 | 133 ms | 137 ms |
| mix-02 | 9.8 s | 42.9 % | 1/3 | 145 ms | 145 ms |
| mix-03 | 10.2 s | 38.1 % | 2/4 | 143 ms | 144 ms |
| mix-04 | 8.7 s | 45.0 % | 2/3 | 148 ms | 148 ms |
| mix-05 | 11.0 s | 10.5 % | 3/4 | 143 ms | 145 ms |
| mix-06 | 7.8 s | 25.0 % | 4/5 | 146 ms | 147 ms |
| mix-07 | 10.3 s | 30.0 % | 1/4 | 151 ms | 151 ms |
| mix-08 | 10.6 s | 34.8 % | 1/5 | 153 ms | 154 ms |
| mix-09 | 9.3 s | 25.0 % | 3/5 | 153 ms | 155 ms |
| mix-10 | 11.6 s | 9.5 % | 5/6 | 141 ms | 145 ms |
| edge-silence | 5.0 s | — | — | — | — |
| edge-short | 0.3 s | — | — | — | — |
| edge-noise | 8.0 s | — | — | — | — |

### base Q5_K_M, vulkan, Italiano

| Clip | Audio | WER | Terms | Median | Max |
|---|--:|--:|--:|--:|--:|
| mix-01 | 7.8 s | 5.6 % | 3/3 | 127 ms | 129 ms |
| mix-02 | 9.8 s | 42.9 % | 1/3 | 137 ms | 139 ms |
| mix-03 | 10.2 s | 38.1 % | 2/4 | 137 ms | 138 ms |
| mix-04 | 8.7 s | 45.0 % | 2/3 | 140 ms | 141 ms |
| mix-05 | 11.0 s | 10.5 % | 3/4 | 136 ms | 138 ms |
| mix-06 | 7.8 s | 25.0 % | 4/5 | 138 ms | 140 ms |
| mix-07 | 10.3 s | 30.0 % | 1/4 | 141 ms | 142 ms |
| mix-08 | 10.6 s | 34.8 % | 1/5 | 146 ms | 147 ms |
| mix-09 | 9.3 s | 25.0 % | 3/5 | 142 ms | 145 ms |
| mix-10 | 11.6 s | 9.5 % | 5/6 | 133 ms | 134 ms |

