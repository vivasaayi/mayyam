// Copyright (c) 2025 Rajan Panneer Selvam
//
// Licensed under the Business Source License 1.1 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.mariadb.com/bsl11
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.


import React from "react";
import { FiMenu } from "react-icons/fi";
import {
  CButton,
  CContainer,
  CHeader,
  CHeaderBrand,
  CHeaderNav,
  CHeaderToggler,
  CNavItem,
  CNavLink,
  CSidebarBrand,
  CSidebarNav,
  CNavTitle,
  CSidebarToggler
} from "@coreui/react";
import { canReviewData, managedViews } from "../../pages/managedViews";
import { Link, NavLink } from "react-router-dom";
import { useNavigate } from "react-router-dom";
import { useAuth } from "../../hooks/useAuth";
import { Outlet } from "react-router-dom";

const AppLayout = () => {
  const [mobile, setMobile] = React.useState(() => window.innerWidth < 992);
  const [sidebarVisible, setSidebarVisible] = React.useState(() => !mobile);
  React.useEffect(() => {
    const media = window.matchMedia("(max-width: 991.98px)");
    const resize = event => {
      setMobile(event.matches);
      setSidebarVisible(!event.matches);
    };
    media.addEventListener("change", resize);
    return () => media.removeEventListener("change", resize);
  }, []);
  React.useEffect(() => {
    if (!mobile || !sidebarVisible) return;
    const close = event => {
      if (event.key === "Escape") setSidebarVisible(false);
    };
    window.addEventListener("keydown", close);
    return () => window.removeEventListener("keydown", close);
  }, [mobile, sidebarVisible]);
  const { logout, user } = useAuth();
  const navigate = useNavigate();

  const handleLogout = async () => {
    try {
      await logout();
    } catch {
      window.alert("Sign out could not be confirmed. Reload and try again.");
      return;
    }
    if (!user?.inventoryOnly) navigate("/login");
  };

  return (
    <div className="d-flex" style={{ minHeight: "100vh" }}>
      <nav
        id="main-navigation"
        className={`d-print-none sidebar sidebar-fixed sidebar-dark ${sidebarVisible ? "show" : "hide"}`}
        aria-hidden={!sidebarVisible}
        inert={!sidebarVisible}
      >
        <CSidebarBrand className="d-md-down-none">
          <div className="text-decoration-none text-white fw-bold">
            NaduMayyam
          </div>
        </CSidebarBrand>
        <CSidebarNav onClick={event => {
          if (window.innerWidth < 992 && event.target.closest("a")) {
            setSidebarVisible(false);
          }
        }}>
          {user?.inventoryOnly ? <>
            <CNavTitle>Inventory</CNavTitle>
            {Object.entries(managedViews).map(([view, label]) => (
              <React.Fragment key={view}>
                {view === "diagnostics" && <CNavTitle>Database performance</CNavTitle>}
                <CNavItem>
                  <CNavLink as={NavLink} end to={"/" + view}>{label}</CNavLink>
                </CNavItem>
              </React.Fragment>
            ))}
          </> : <>
          <CNavTitle>Features</CNavTitle>
          <CNavItem>
            <CNavLink as={Link} to="/">Dashboard</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/sync-runs">Sync Runs</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/cloud-resources">Cloud Resources</CNavLink>
          </CNavItem>
          {canReviewData(user) && <CNavItem>
            <CNavLink as={Link} to="/data-pillars">AWS data pillars</CNavLink>
          </CNavItem>}
          <CNavItem>
            <CNavLink as={Link} to="/pillar-scorecards">Pillar Scorecards</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/databases">Databases</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/kafka">Kafka</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/kinesis-analysis">Kinesis Analysis</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/kubernetes">Kubernetes</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/cost-analytics">Cost Analytics</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/performance-analysis">Performance Analysis</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/aurora-clusters">Aurora Clusters</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/slow-queries">Slow Query Analysis</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/query-fingerprints">Query Fingerprints</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/explain-plans">Explain Plans</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/ai-analysis">AI Analysis</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/chaos">Chaos Engineering</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/csv-comparer">CSV Comparer</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/chat">AI Chat</CNavLink>
          </CNavItem>

          <CNavTitle>Settings</CNavTitle>
          <CNavItem>
            <CNavLink as={Link} to="/cloud-accounts">Cloud Accounts</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/llm-providers">LLM Providers</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/manage-kubernetes-clusters">Kubernetes Clusters</CNavLink>
          </CNavItem>
          <CNavItem>
            <CNavLink as={Link} to="/query-templates">Query Templates</CNavLink>
          </CNavItem>
          {process.env.NODE_ENV === "development" && (
            <CNavItem>
              <CNavLink as={Link} to="/debug">Debug</CNavLink>
            </CNavItem>
          )}
          </>}
        </CSidebarNav>
        <CSidebarToggler 
          className="d-none d-lg-flex"
          onClick={() => setSidebarVisible(!sidebarVisible)} 
        />
      </nav>
      {mobile && sidebarVisible && (
        <button type="button" aria-label="Close navigation" className="sidebar-backdrop show border-0"
          onClick={() => setSidebarVisible(false)} />
      )}

      <div className="wrapper d-flex flex-column min-vh-100" style={{ minWidth: 0, marginLeft: !mobile && sidebarVisible ? '256px' : '0', width: '100%', transition: 'margin-left 0.15s' }}>
        <CHeader position="sticky" className="mb-4">
          <CContainer fluid className="d-flex align-items-center">
            <CHeaderBrand className="me-auto">
              <CHeaderToggler
                aria-label="Toggle navigation"
                aria-controls="main-navigation"
                aria-expanded={sidebarVisible}
                onClick={() => setSidebarVisible(visible => !visible)}
              >
                <FiMenu size={22} aria-hidden="true" />
              </CHeaderToggler>
              <span className="ms-2 fs-4">NaduMayyam</span>
            </CHeaderBrand>
            <CHeaderNav>
              {user?.inventoryOnly ? (
                <CNavItem><CButton size="sm" color="secondary" onClick={handleLogout}>Sign out</CButton></CNavItem>
              ) : user && (
                <CNavItem>
                  <CNavLink 
                    href="#" 
                    onClick={(e) => {
                      e.preventDefault();
                      handleLogout();
                    }}
                    style={{ cursor: "pointer" }}
                  >
                    Logout ({user.username})
                  </CNavLink>
                </CNavItem>
              )}
            </CHeaderNav>
          </CContainer>
        </CHeader>

        <div className="body flex-grow-1">
          <CContainer fluid className="h-auto px-3 px-md-4">
            <Outlet />
          </CContainer>
        </div>
      </div>
    </div>
  );
};

export default AppLayout;
