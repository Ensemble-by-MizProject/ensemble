import { memo } from "react";

const signature = "M67 106 C95 105 124 72 112 71 S84 118 111 106 Q138 95 133 88 C128 81 105 116 135 104 S144 98 150 100 S163 85 166 94 S174 100 195 92";

function Quill() {
  return (
    <>
      <path className="draft-art__trace" pathLength="1" d={signature} />
      <path className="draft-art__underline" pathLength="1" d="M91 123 Q149 105 218 109 Q230 110 210 116" />
      <g className="draft-art__quill" style={{ offsetPath: `path("${signature}")` }}>
        <path className="draft-art__wash" d="M13 -20 Q15 -51 31 -59 L30 -49 Q36 -67 77 -77 Q72 -51 61 -46 L51 -43 L60 -43 Q47 -23 22 -20 L36 -29 Z" />
        <path d="M0 0 Q22 -41 64 -68 M21 -31 L24 -44 M32 -44 L36 -54 M39 -50 L53 -54 M26 -36 L44 -41" />
        <path fill="currentColor" d="M0 0 L4 -12 L10 -9 Z" />
      </g>
    </>
  );
}

function Book() {
  return (
    <>
      <path className="draft-art__wash" d="M160 116 Q126 100 74 107 V54 Q124 46 160 66 Q196 46 246 54 V107 Q194 100 160 116Z" />
      <g className="draft-art__pages">
        <path className="draft-art__paper" d="M160 110 Q134 91 84 94 V34 Q131 34 160 59 Q189 34 236 34 V94 Q186 91 160 110Z" />
        <path d="M160 110 V59 Q179 31 219 23 V34 M160 59 Q141 31 101 23 V34" />
        {[0, 12, 24].map((y) => (
          <path key={y} className="draft-art__trace" pathLength="1" transform={`translate(0 ${y})`}
            d="M97 53 Q124 54 146 65 M174 65 Q196 54 223 53" />
        ))}
      </g>
    </>
  );
}

function Hearts() {
  return (
    <path className="draft-art__trace" pathLength="1"
      d="M38 96 C93 124 179 70 148 42 Q133 31 121 49 C104 9 38 62 126 108 C150 121 184 92 213 72 C248 47 205 20 193 51 C169 18 133 74 200 104 Q238 122 282 87" />
  );
}

function Tags() {
  return (
    <>
      <path className="draft-art__trace" pathLength="1" d="M68 65 C121 69 141 3 169 22 C193 40 123 55 155 44" />
      {[-36, 33, -5].map((angle) => (
        <g key={angle} className="draft-art__tag" style={{ transform: `rotate(${angle}deg)` }}>
          <path className="draft-art__paper" d="M130 55 L148 32 H164 L182 55 V119 Q182 124 177 124 H135 Q130 124 130 119Z" />
          <circle cx="156" cy="44" r="4" className="draft-art__wash" />
          <path d="M141 76 H171 M141 87 H165" />
        </g>
      ))}
    </>
  );
}

function Folder() {
  return (
    <>
      <path className="draft-art__paper" d="M97 109 V42 Q97 36 103 36 H140 L151 48 H214 V111Z" />
      <g className="draft-art__sheet">
        <path className="draft-art__paper" d="M121 100 V24 H181 L200 43 V100Z" />
        <path d="M181 24 V43 H200 M134 48 H166 M134 58 H183" />
      </g>
      <path className="draft-art__paper" d="M97 112 L110 68 H231 L218 112 Q217 117 210 117 H103 Q96 117 97 112Z" />
      <path className="draft-art__trace" pathLength="1" d="M145 92 L156 102 L179 80" />
    </>
  );
}

const scenes = [Quill, Book, Hearts, Tags, Folder];

export const DraftBackdrop = memo(function DraftBackdrop({ step }: { step: number }) {
  const Scene = scenes[step];
  if (!Scene) return null;
  return (
    <div className="draft-art" aria-hidden="true">
      <svg viewBox="0 0 320 144" preserveAspectRatio="none" focusable="false">
        <g className="draft-art__lines" strokeWidth="1.3">
          {[0, 1, 2, 3, 4].map((i) => (
            <path key={i} d={`M-220 90 Q-80 ${-46 + i * 19} 37 ${45 + i * 6} T234 ${78 + i * 6} T540 40`} />
          ))}
        </g>
      </svg>
      <svg viewBox="0 0 320 144" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" focusable="false">
        <Scene />
      </svg>
    </div>
  );
});
