import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom'
import { AuthProvider } from './auth/AuthContext'
import { ProtectedRoute } from './auth/ProtectedRoute'
import { LoginPage } from './pages/LoginPage'
import { Shell } from './pages/Shell'
import { DashboardPage } from './pages/DashboardPage'
import { UploadsPage } from './pages/UploadsPage'
import { ConfigsPage } from './pages/ConfigsPage'
import { ValidationsPage } from './pages/ValidationsPage'
import { AuditPage } from './pages/AuditPage'
import { QueryPage } from './pages/QueryPage'
import { UsersPage } from './pages/UsersPage'
import { DbOverviewPage } from './pages/DbOverviewPage'
import { PermissionsPage } from './pages/PermissionsPage'
import { DocumentationPage } from './pages/DocumentationPage'

function App() {
  return (
    <BrowserRouter>
      <AuthProvider>
        <Routes>
          <Route path="/login" element={<LoginPage />} />
          <Route
            path="/"
            element={
              <ProtectedRoute>
                <Shell />
              </ProtectedRoute>
            }
          >
            <Route index element={<DashboardPage />} />
            <Route path="uploads" element={<UploadsPage />} />
            <Route path="configs" element={<ConfigsPage />} />
            <Route path="validations" element={<ValidationsPage />} />
            <Route path="audit" element={<AuditPage />} />
            <Route path="query" element={<QueryPage />} />
            <Route path="db" element={<DbOverviewPage />} />
            <Route path="permissions" element={<PermissionsPage />} />
            <Route path="docs" element={<DocumentationPage />} />
            <Route path="users" element={<UsersPage />} />
          </Route>
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </AuthProvider>
    </BrowserRouter>
  )
}

export default App
