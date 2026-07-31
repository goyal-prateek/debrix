const highlightedCells = [
  [2, 1],
  [7, 2],
  [12, 1],
  [18, 3],
  [23, 2],
  [27, 5],
  [4, 6],
  [10, 7],
  [15, 5],
  [20, 8],
  [25, 7],
  [1, 11],
  [6, 13],
  [13, 10],
  [17, 12],
  [22, 14],
  [28, 11],
  [9, 16],
  [15, 17],
  [24, 18],
] as const;

export function AuthGridBackground() {
  return (
    <div className="auth-grid-background" aria-hidden="true">
      <div className="auth-grid-glow" />
      <svg
        className="auth-grid-pattern"
        viewBox="0 0 1440 960"
        preserveAspectRatio="xMidYMid slice"
      >
        <defs>
          <pattern
            id="auth-grid"
            width="48"
            height="48"
            patternUnits="userSpaceOnUse"
          >
            <path d="M 48 0 L 0 0 0 48" />
          </pattern>
        </defs>
        <rect width="100%" height="100%" fill="url(#auth-grid)" />
        <g className="auth-grid-cells">
          {highlightedCells.map(([column, row], index) => (
            <rect
              key={`${column}-${row}`}
              className={`auth-grid-cell auth-grid-cell-${(index % 5) + 1}`}
              x={column * 48 + 1}
              y={row * 48 + 1}
              width="46"
              height="46"
              rx="3"
            />
          ))}
        </g>
      </svg>
      <div className="auth-grid-vignette" />
    </div>
  );
}
