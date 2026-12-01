import type { ReactNode } from "react";
import { ChevronRight } from "lucide-react";

export default function Disclosure({ label, children, className = "" }: { label: ReactNode; children: ReactNode; className?: string }) {
  return <details className={`disclosure ${className}`}>
    <summary><ChevronRight size={14} aria-hidden="true" /><span>{label}</span></summary>
    <div className="disclosure-body">{children}</div>
  </details>;
}
