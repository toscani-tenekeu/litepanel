export default function Meter(props: { used: number; total: number }) {
  const pct = () => (props.total > 0 ? Math.min(100, (props.used / props.total) * 100) : 0)
  return (
    <div class="meter" classList={{ hot: pct() >= 75 && pct() < 90, full: pct() >= 90 }}><i style={{ width: pct() + '%' }} /></div>
  )
}
