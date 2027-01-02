import type { ParentProps } from 'solid-js';
import type { JSX } from '@solidjs/web';

interface FloatingTooltipProps extends ParentProps {
  x: number;
  y: number;
  /** Gap in px between anchor bottom and tooltip top. Default: 4 */
  offset?: number;
  class?: string;
}

export function FloatingTooltip(props: FloatingTooltipProps): JSX.Element {
  return (
    <div
      class={`pointer-events-none fixed z-50 border rounded-md px-2 py-1 text-xs shadow-sm bg-secondary border-primary ${props.class ?? ''}`}
      style={{ left: `${props.x}px`, top: `${props.y + (props.offset ?? 4)}px` }}
    >
      {props.children}
    </div>
  );
}
