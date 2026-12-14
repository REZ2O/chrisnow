import type { JSX } from "solid-js";

type IconProps = { size?: number; class?: string };

function base(props: IconProps, children: JSX.Element) {
  const size = props.size ?? 18;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="1.6"
      stroke-linecap="round"
      stroke-linejoin="round"
      class={props.class}
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export function SnowflakeIcon(props: IconProps) {
  return base(
    props,
    <>
      <path d="M12 2.5v19M3.8 7.25l16.4 9.5M20.2 7.25l-16.4 9.5" />
      <path d="M9.4 4.3 12 6.4l2.6-2.1M9.4 19.7 12 17.6l2.6 2.1" />
    </>,
  );
}

export function PlowIcon(props: IconProps) {
  return base(
    props,
    <>
      <path d="M9.6 3.6h4.8M12 3.6v7" />
      <path d="M7.8 10.6h8.4l-.9 4.7a3.3 3.3 0 0 1-6.6 0Z" />
      <path d="M12 18.9v1.6" />
    </>,
  );
}

export function ClearIcon(props: IconProps) {
  return base(
    props,
    <>
      <circle cx="12" cy="12" r="3.2" />
      <path d="M12 2.8v2.4M12 18.8v2.4M2.8 12h2.4M18.8 12h2.4M5.5 5.5l1.7 1.7M16.8 16.8l1.7 1.7M18.5 5.5l-1.7 1.7M7.2 16.8l-1.7 1.7" />
    </>,
  );
}

export function MoonIcon(props: IconProps) {
  return base(props, <path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z" />);
}

export function SunIcon(props: IconProps) {
  return base(
    props,
    <>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5 5l1.5 1.5M17.5 17.5 19 19M19 5l-1.5 1.5M6.5 17.5 5 19" />
    </>,
  );
}

export function ChevronIcon(props: IconProps) {
  return base(props, <path d="m6 9 6 6 6-6" />);
}

export function CloudIcon(props: IconProps) {
  return base(
    props,
    <path d="M7 18h10.5a3.5 3.5 0 0 0 .4-7 5.5 5.5 0 0 0-10.6-1.2A4 4 0 0 0 7 18Z" />,
  );
}

export function GearIcon(props: IconProps) {
  return base(
    props,
    <>
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 14.5a1.7 1.7 0 0 0 .3 1.9l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-2.9 1.2v.2a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.6 1.7 1.7 0 0 0-1.9.4l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0-1.2-2.9h-.2a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.6-1.1 1.7 1.7 0 0 0-.4-1.9l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.9.3h.1a1.7 1.7 0 0 0 1-1.5v-.2a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.6 1.7 1.7 0 0 0 1.9-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.9v.1a1.7 1.7 0 0 0 1.5 1h.2a2 2 0 0 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1Z" />
    </>,
  );
}

export function CloseIcon(props: IconProps) {
  return base(props, <path d="M6 6l12 12M18 6 6 18" />);
}
