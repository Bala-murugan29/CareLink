export function BrandMark({ className = 'h-6 w-6' }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 28 28"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className={className}
      aria-hidden="true"
    >
      <rect x="2" y="6" width="14" height="16" rx="4" stroke="currentColor" strokeWidth="2.2" />
      <rect x="12" y="6" width="14" height="16" rx="4" stroke="var(--accent-primary)" strokeWidth="2.2" />
      <path d="M9 11.5V16.5M6.5 14H11.5" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" />
      <path d="M16.5 14L18.2 15.7L21.5 12.3" stroke="var(--accent-success)" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
