import lockup from "../assets/kural-lockup.png";

export function BootSplash() {
  return (
    <div className="absolute inset-0 z-30 grid place-items-center bg-ink">
      <img
        src={lockup}
        alt="Kural Studio"
        className="h-auto w-[min(320px,70vw)] object-contain"
        draggable={false}
      />
    </div>
  );
}
