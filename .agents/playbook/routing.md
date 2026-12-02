# Routing model

File ini milik project: installer hanya membuatnya jika belum ada, dan tidak menimpanya.
Sesuaikan setelah membandingkan model pada fase nyata.

| Peran | Utama | Fallback 1 | Fallback 2 |
|---|---|---|---|
| Planning, spec, review PRD/PLAN | claudeAgent claude-opus-5-5 (effort high) | antigravity gemini-4-neon (thought_level high) | - |
| Eksekusi fase rutin | claudeAgent claude-sonnet-5-5 (effort medium) | antigravity gemini-4-neon (thought_level medium) | - |
| Eksekusi fase inti/sulit | claudeAgent claude-opus-5-5 (effort high) | antigravity gemini-4-neon (thought_level high) | - |
| Review silang | keluarga model BERBEDA dari penulis kode: antigravity gemini-4-neon (medium) | claudeAgent claude-opus-5-5 (medium) | - |
| Eksplorasi / cari kode | claudeAgent claude-haiku-5-5 (effort low) | antigravity gemini-3.8-flash (thought_level low) | - |

Aturan:
- Review silang: lewati baris yang keluarganya sama dengan model penulis kode.
- Hanya keluarga Claude (claudeAgent) dan Gemini (antigravity); jangan pakai Codex/ChatGPT.
- Opsi (`effort`, `thought_level`) mengikuti nama opsi dari `orchestrator_capabilities`.
