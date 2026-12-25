// Original, grid-aligned landscape shared by onboarding and the small run monitor.
function Spruce({
  x,
  y,
  s = 1,
  c = '#1b625d',
  d = '#154d51',
}: {
  x: number;
  y: number;
  s?: number;
  c?: string;
  d?: string;
}) {
  return (
    <g transform={'translate(' + x + ' ' + y + ') scale(' + s + ')'}>
      <path fill={d} d="M-1 0v-4h-5v-2h2v-3h2v-1h-2v-2h2v-3h1v-3h2v3h1v3h2v2H2v1h2v3h2v2H1v4Z" />
      <path fill={c} d="M-1-18h1v14h-6v-2h2v-3h2v-1h-2v-2h2v-3h1Z" />
    </g>
  );
}
export function Landscape({ live = false }: { live?: boolean }) {
  return (
    <svg
      className="scene"
      aria-hidden
      viewBox="0 0 240 70"
      preserveAspectRatio="xMaxYMax slice"
      shapeRendering="crispEdges"
    >
      <rect width="240" height="70" fill={live ? '#d1e7ec' : '#d8edf3'} />
      <path fill="#ecf7f6" d="M0 23H240V51H0Z" />
      <path fill="#e1f2f3" d="M0 11H240V28H0Z" />
      <path
        fill="#fff"
        d="M96 18h6v-3h8v-2h8v4h9v2H96ZM166 12h6V9h6V6h8v3h5v2h7v2h-32ZM208 24h10v-3h10v-4h12v8h-32Z"
      />
      <path fill="#f9cb78" d="M145 8h8v2h3v3h2v8h-2v3h-3v2h-8v-2h-3v-3h-2v-8h2v-3h3Z" />
      <path fill="#ffdf8b" d="M145 8h8v2h3v3h2v5h-18v-5h2v-3h3Z" />
      <path fill="#fff9e5" d="M132 22h12v-2h7v4h-19ZM158 16h7v-2h9v3h-16Z" />
      <path
        fill="#a8d0d4"
        d="M0 51h64v-6h18v-5h9v-3h8v-3h9v-5h6v-3h6v-2h6v5h5v4h6v4h5v3h7v-3h6v-5h5v-4h4v-4h4v-3h6v-4h4v-2h7v4h4v5h4v3h5v7h7v-4h5v-5h5v-4h8v-4h7v-5h6v-3h4v48H0Z"
      />
      <path
        fill="#f2faf8"
        d="M160 28h4v-4h4v-3h6v-4h4v-2h7v4h4v5h4v3h-8v-4h-4v-3h-3v5h-5v-2h-3v5h-4v3h-6ZM109 29h5v-3h6v-2h6v5h5v4h-5v-2h-5v-3h-4v3h-8ZM219 21h4v-4h7v-5h6v-3h4v7h-4v2h-6v5h-4v-3h-7Z"
      />
      <path
        fill="#83b9be"
        d="M76 47h19v-3h10v-4h10v-4h11v4h7v3h7v3h10v-5h8v-4h10v-5h9v-4h4v-6h4v5h4v4h5v3h8v3h8v-4h7v-4h7v-3h6v-3h10v35H76Z"
      />
      <path
        fill="#76b2a3"
        d="M0 50h56v-2h9v-4h12v-2h8v-3h10v4h12v3h10v3h14v2h14v-4h17v-3h18v-4h14v-3h24v-5h22v24H0Z"
      />
      <path fill="#a6dadd" d="M0 52h240v18H0Z" />
      <path fill="#ddf4ec" d="M73 54h69v1H73ZM107 58h34v1h-34ZM120 63h19v1h-19ZM76 61h24v1H76Z" />
      <path
        fill="#4e9980"
        d="M129 52h14v-3h10v-4h9v-3h15v-3h21v2h20v-3h22v32h-85v-4h-8v-4h-6v-3h-7v-3h-5Z"
      />
      {[141, 148, 157, 162, 168, 198, 203, 214, 219, 230].map((x, i) => (
        <Spruce
          key={x}
          x={x}
          y={i < 3 ? 51 : 47}
          s={i % 2 === 0 ? 0.65 : 0.85}
          c="#408d78"
          d="#347a70"
        />
      ))}
      <path fill="#9acd80" d="M142 52h15v-3h18v-2h23v2h12v-3h30v24h-84v-4h-9v-4h-5Z" />
      <path fill="#719f5a" d="M156 56h28v-2h19v-2h37v18h-77v-4h-7Z" />
      <g transform="translate(168 24)">
        <path fill="#81503f" d="M22 0h5v13h-5Z" />
        <path fill="#4d4943" d="M21 0h7v2h-7Z" />
        <path fill="#fafdf9" opacity=".88" d="M23-3h4v-3h-4ZM26-8h6v-3h-6ZM31-13h7v-2h-7Z" />
        <path fill="#573f34" d="M0 15h34v12H0Z" />
        <path fill="#d79757" d="M2 15h30v11H2Z" />
        <path fill="#f5ce81" d="M3 16h15v10H3Z" />
        <path fill="#784734" d="M7 18h6v9H7ZM16 15h2v11h-2ZM24 15h2v11h-2Z" />
        <path fill="#59433e" d="M-2 14h3v-3h3V8h3V5h3V2h15v3h3v3h3v3h3v3h2v3H-2Z" />
        <path fill="#c26b42" d="M-1 13h3v-3h3V7h3V4h3V2h14v3h3v3h3v3h3v3H-1Z" />
        <path fill="#eb9857" d="M-1 13h3v-3h3V7h3V4h3V2h14v2H12v3H9v3H6v3H3v2h-4Z" />
        <path fill="#795242" d="M4 14v-3h3V8h3V6h2v2h3v3h3v3Z" />
        <path fill={live ? '#fff49b' : '#b2e4db'} d="M9 10h4v4H9ZM20 19h3v4h-3ZM27 19h3v4h-3Z" />
        <path fill="#f0b260" d="M11 22h1v1h-1Z" />
      </g>
      <path fill="#f1d59a" d="M175 51h6v3h5v3h-9v4h-8v4h-7v5h-13v-5h8v-3h8v-4h8v-3h4v-2h-2Z" />
      <path fill="#256759" d="M178 70v-3h8v-3h12v-3h10v-5h12v-3h20v17Z" />
      <Spruce x={159} y={56} s={1.4} />
      <Spruce x={211} y={55} s={1.6} />
      <Spruce x={224} y={60} s={2.2} />
      <Spruce x={238} y={58} s={1.8} />
      <path fill="#305b4b" d="M0 58h18v2h25v-3h19v3h14v3h18v3h15v4H0Z" />
      <path fill="#65a567" d="M0 56h18v2h25v-3h19v3h14v3h18v3h15v3H94v-1H76v-2H55v-3H0Z" />
      <path
        fill="#ffe18c"
        d="M144 55h2v2h-2ZM151 57h2v2h-2ZM196 58h2v2h-2ZM206 56h2v2h-2ZM215 63h2v2h-2Z"
      />
    </svg>
  );
}
