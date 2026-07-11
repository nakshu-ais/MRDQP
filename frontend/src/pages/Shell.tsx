import { NavLink, Outlet, useNavigate } from 'react-router-dom'
import { useAuth } from '../auth/AuthContext'

const NAV = [
  { to: '/', label: 'Dashboard', end: true },
  { to: '/uploads', label: 'Uploads' },
  { to: '/configs', label: 'Configurations' },
  { to: '/validations', label: 'Validations' },
  { to: '/audit', label: 'Audit & Lineage' },
  { to: '/query', label: 'Query' },
  { to: '/db', label: 'DB Overview' },
  { to: '/permissions', label: 'Permissions' },
  { to: '/docs', label: 'Documentation' },
  { to: '/users', label: 'Users' },
]

export function Shell() {
  const { user, logout } = useAuth()
  const navigate = useNavigate()

  async function onLogout() {
    await logout()
    navigate('/login', { replace: true })
  }

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">Market Risk</div>
        <nav>
          {NAV.map((item) => (
            <NavLink
              key={item.to}
              to={item.to}
              end={item.end}
              className={({ isActive }) => (isActive ? 'nav-item active' : 'nav-item')}
            >
              {item.label}
            </NavLink>
          ))}
        </nav>
        <div className="sidebar-footer">
          <div className="who">
            <div className="who-name">{user?.display_name ?? user?.username}</div>
            <div className="who-roles">{user?.roles.join(', ')}</div>
          </div>
          <button className="logout" onClick={onLogout}>
            Sign out
          </button>
        </div>
      </aside>
      <main className="content">
        <Outlet />
      </main>
    </div>
  )
}
