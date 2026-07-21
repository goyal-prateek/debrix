import debrixLogoDark from "@debrix/design-system/assets/debrix-logo-dark.svg";
import debrixLogoLight from "@debrix/design-system/assets/debrix-logo-light.svg";
import { cn } from "./ui/cn";

type Props = {
  className?: string;
};

export function BrandMark({ className }: Props) {
  return (
    <span
      className={cn("relative block shrink-0", className)}
      aria-hidden="true"
    >
      <img
        src={debrixLogoLight}
        alt=""
        width={512}
        height={512}
        className="debrix-brand-mark-light block h-full w-full"
        decoding="async"
      />
      <img
        src={debrixLogoDark}
        alt=""
        width={512}
        height={512}
        className="debrix-brand-mark-dark absolute inset-0 h-full w-full"
        decoding="async"
      />
    </span>
  );
}
