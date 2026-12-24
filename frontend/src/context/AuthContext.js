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


import React, { createContext, useState, useEffect } from "react";
import axios from "axios";
import { signOutPasskey } from "./passkeyLogout";
import { jwtDecode } from "jwt-decode";

export const AuthContext = createContext();

export const AuthProvider = ({ children }) => {
  const [isAuthenticated, setIsAuthenticated] = useState(false);
  const [user, setUser] = useState(null);
  const [token, setToken] = useState(localStorage.getItem("token"));
  const [isLoading, setIsLoading] = useState(true);

  useEffect(() => {
    let active = true;
    const stored = localStorage.getItem("token");
    const headers = stored ? { Authorization: `Bearer ${stored}` } : {};
    axios.get("/api/auth/profile", { headers }).then(({ data, headers: responseHeaders }) => {
      if (!active) return;
      if (responseHeaders["x-mayyam-session"] === "cookie") {
        localStorage.removeItem("token");
        delete axios.defaults.headers.common.Authorization;
        setToken(null);
      } else if (stored) {
        axios.defaults.headers.common.Authorization = headers.Authorization;
      }
      setUser({ ...data, inventoryOnly: responseHeaders["x-mayyam-access"] === "inventory" });
      setIsAuthenticated(true);
    }).catch(() => {
      if (active) {
        localStorage.removeItem("token");
        setToken(null);
      }
    }).finally(() => {
      if (active) setIsLoading(false);
    });
    return () => { active = false; };
  }, []);

  const login = async (credentials) => {
    try {
      const { data } = await axios.post("/api/auth/login", credentials);
      if (data.token) {
        // Compatibility with unmanaged development servers.
        localStorage.setItem("token", data.token);
        axios.defaults.headers.common.Authorization = `Bearer ${data.token}`;
        setToken(data.token);
        setUser(jwtDecode(data.token));
      } else {
        localStorage.removeItem("token");
        setToken(null);
        const profile = await axios.get("/api/auth/profile");
        setUser({ ...profile.data, inventoryOnly: profile.headers["x-mayyam-access"] === "inventory" });
      }
      setIsAuthenticated(true);
      return true;
    } catch {
      return false;
    }
  };

  const logout = async () => {
    if (user?.inventoryOnly) {
      return signOutPasskey(window.fetch.bind(window), url => window.location.replace(url));
    }
    let gatewayLogout = false;
    if (!token) {
      try {
        const response = await axios.post("/api/auth/logout", {});
        gatewayLogout = response.headers["x-operator-logout"] === "signed-out";
      } catch (error) {
        if (error.response?.status !== 401) throw error;
      }
    }
    localStorage.removeItem("token");
    delete axios.defaults.headers.common["Authorization"];
    if (gatewayLogout) {
      window.location.replace("/_identity/signed-out");
      return;
    }
    setUser(null);
    setToken(null);
    setIsAuthenticated(false);
  };

  const register = async (userData) => {
    try {
      await axios.post("/api/auth/register", userData);
      return true;
    } catch (error) {
      console.error("Registration failed:", error);
      return false;
    }
  };

  return (
    <AuthContext.Provider
      value={{
        isAuthenticated,
        user,
        token,
        isLoading,
        login,
        logout,
        register
      }}
    >
      {children}
    </AuthContext.Provider>
  );
};
