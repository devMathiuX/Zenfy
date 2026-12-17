# Zenfy brand guidelines (draft)

- **Status:** Phase 0 draft. Logo direction chosen: **B, Hidden Z** (see
  [`concepts/`](concepts/)). Final assets land in Phase 5.

## Personality and voice

Calm, confident, quick, friendly. Short, warm, plain words: "Sent.",
"Ready when you are.", "Quiet Maple wants to send you 3 photos."
Technical terms (QUIC, mDNS) appear only in advanced settings and logs.

## Name

Always lowercase in the wordmark (**zenfy**); "Zenfy" in running text.
From "send files" (sen-fy), with "zen" as the attitude.

## Colour

| Token | Hex | Use |
|---|---|---|
| `--zen-ink` | `#0F1A1C` | Primary text (light), dark background |
| `--zen-paper` | `#F6F4EF` | Light background |
| `--zen-jade` | `#2BB39A` | Brand primary: logo, progress, filled actions |
| `--zen-jade-deep` | `#1A7A69` | Pressed/hover, text on light |
| `--zen-mist` | `#C9D6D3` | Borders, subtle surfaces |
| `--zen-ember` | `#FF7A59` | Incoming-offer accent, sparingly |
| `--zen-error` | `#C23E3E` | Errors (light theme) |
| `--zen-error-dark` | `#E57373` | Errors (dark theme) |

### Contrast check (WCAG 2.x, measured)

| Pair | Ratio | AA normal text (4.5) | AA large / UI (3.0) |
|---|---|---|---|
| ink on paper | 16.12 | pass | pass |
| jade on paper | 2.38 | fail | fail |
| jade on ink | 6.77 | pass | pass |
| ink on jade (button label) | 6.77 | pass | pass |
| paper on jade (button label) | 2.38 | fail | fail |
| jade-deep `#1C7F6E` on paper | **4.43** | **fail (just)** | pass |
| error `#D64545` on paper | **3.98** | **fail** | pass |
| error on ink | 4.05 | fail | pass |
| ember on paper | 2.34 | fail | fail |
| mist on paper | 1.36 | decorative only | fail |

Ratios above are for the original spec values. **Applied adjustments (ADR 0007):**

- `--zen-jade-deep` → `#1A7A69` (4.74 on paper): passes AA for body text.
- `--zen-error` → `#C23E3E` on light (4.71); add `--zen-error-dark: #E57373`
  for dark theme (5.93 on ink).
- Labels on jade buttons use **ink**, never paper/white.
- Jade and ember are never used for text on paper; mist borders on paper need a
  3:1 companion (e.g. jade-deep) when they are the only cue for a control.

## Typography

- UI: **Manrope** (variable, SIL OFL 1.1), subset to Latin + Latin Extended.
- Codes, IPs, verification digits: **JetBrains Mono** (SIL OFL 1.1), digits and
  a few symbols only.

## Motion and sound

Slow in, gentle out. Discovery ripple breathes on a 4 s loop; completion is one
soft ring from the avatar. Respect reduced motion. Sounds (wooden "tok" on
receive, light chime on completion) are off by default on desktop.

## Trademark

Code and asset files are Apache-2.0 OR MIT. The Zenfy name and logo identify
the official project; forks should use a different name and mark.
