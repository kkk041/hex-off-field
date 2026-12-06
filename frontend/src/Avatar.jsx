export default function Avatar({ person, large = false }) {
  return <span className={`avatar tone-${person.id % 5}${large ? ' large' : ''}`} aria-hidden="true">
    {Array.from(person.nickname)[0]?.toUpperCase()}
  </span>
}
