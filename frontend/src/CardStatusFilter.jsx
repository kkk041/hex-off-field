import Select from './Select.jsx'
export const cardStatusLabels = {
  enabled: '启用',
  retired: '弃用',
  disabled: '停用',
}

export default function CardStatusFilter({ value, onChange }) {
  return <label className="card-status-filter">状态
    <Select value={value} onChange={event => onChange(event.target.value)}>
      <option value="all">全部</option>
      {Object.entries(cardStatusLabels).map(([status, label]) =>
        <option key={status} value={status}>{label}</option>
      )}
    </Select>
  </label>
}
