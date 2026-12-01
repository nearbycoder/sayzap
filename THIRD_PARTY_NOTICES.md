# Third-party notices

Sayzap is proprietary software (see the EULA). It includes or downloads the open-source
components below. Each one's license allows commercial redistribution; the full license texts
ship in the app bundle under `licenses/` and in the source repository.

## Machine-learning models (downloaded on first run, never bundled except Silero VAD)

| Model | Use | License | Source |
| --- | --- | --- | --- |
| OpenAI Whisper (base, small, large-v3-turbo), ggml conversions | Speech recognition | MIT — © 2022 OpenAI; conversions © ggerganov / ggml authors | github.com/openai/whisper · huggingface.co/ggerganov/whisper.cpp |
| Silero VAD v6.2 (ggml conversion) — bundled | Voice-activity detection | MIT — © 2020–present Silero Team; conversion © ggml-org | github.com/snakers4/silero-vad · huggingface.co/ggml-org/whisper-vad |
| Qwen3.5 0.8B and 2B (Q4_K_M GGUF) | Text cleanup and rewrite modes | Apache License 2.0 — © Alibaba Cloud (Qwen team); quantization by Unsloth | huggingface.co/Qwen · huggingface.co/unsloth |

## Native libraries compiled into Sayzap

| Component | License |
| --- | --- |
| whisper.cpp v1.9.6 | MIT — © 2023–2026 The ggml authors |
| llama.cpp (via `llama-cpp-sys-2` 0.1.161) and ggml | MIT — © 2023–2026 The ggml authors |
| `llama-cpp-2` / `llama-cpp-sys-2` Rust bindings | MIT or Apache-2.0 — © utilityai |
| Rune (UI framework) | MIT — © Anomaly |
| Rune's bundled fonts and vendored crates (Inter, winit, wgpu-hal, naga, parley, AccessKit) | See Rune's THIRD_PARTY_NOTICES (OFL-1.1, Apache-2.0, MIT) |
| cpal (audio capture) | Apache-2.0 — © The CPAL contributors |
| ed25519-dalek, curve25519-dalek | BSD-3-Clause — © isis agora lovecruft, Henry de Valence and contributors |
| sha2, base64, hex, semver, serde, serde_json, regex, chrono, crossbeam, log, dirs, thiserror, anyhow | MIT or Apache-2.0 |
| ureq, rustls, rustls-platform-verifier, webpki | MIT / Apache-2.0 / ISC |
| ring (via rustls) | ISC and OpenSSL-style — see its LICENSE |
| hound (WAV reading, developer tools) | Apache-2.0 |
| png | MIT or Apache-2.0 |
| objc2 family (macOS) | MIT |
| windows-sys (Windows) | MIT or Apache-2.0 — © Microsoft |
| x11rb, zbus, arboard (Linux) | MIT or Apache-2.0 |

## Fonts

| Font | License |
| --- | --- |
| Inter 4.1 (bundled by Rune) | SIL Open Font License 1.1 — © The Inter Project Authors |
| Bricolage Grotesque | SIL Open Font License 1.1 — © 2022 The Bricolage Grotesque Project Authors |
| JetBrains Mono | SIL Open Font License 1.1 — © 2020 The JetBrains Mono Project Authors |

## Notes

- Model weights are downloaded from Hugging Face at pinned revisions and verified against their
  SHA-256 checksums before use.
- The Apache-2.0 models are used unmodified (quantized GGUF files as published).
- A machine-readable list of every Rust dependency and its license is produced with
  `cargo about`/`cargo deny` during release builds (see RELEASE.md).
