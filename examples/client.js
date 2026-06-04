const API_BASE_URL = 'https://api.example.com/v1';

async function apiRequest(url, options = {}) {
    const response = await fetch(`${API_BASE_URL}${url}`, {
        ...options,
        headers: {
            'Content-Type': 'application/json',
            ...options.headers,
        },
    });

    if (!response.ok) {
        throw new Error(`HTTP error! status: ${response.status}`);
    }

    return response.json();
}

async function listUsers(page = 1, perPage = 10) {
    const params = new URLSearchParams({ page, perPage });
    return apiRequest(`/users?${params}`);
}

async function createUser(userData) {
    return apiRequest('/users', {
        method: 'POST',
        body: JSON.stringify({
            name: userData.name,
            email: userData.email,
            age: userData.age,
            role: userData.role
        }),
    });
}

async function getUserById(id) {
    const response = await apiRequest(`/users/${id}`);
    return {
        id: response.id,
        name: response.name,
        email: response.email,
        age: response.age,
        role: response.role
    };
}

async function updateUser(id, userData) {
    return apiRequest(`/users/${id}`, {
        method: 'PUT',
        body: JSON.stringify({
            name: userData.name,
            email: userData.email,
            age: userData.age,
            role: userData.role
        }),
    });
}

async function deleteUser(id) {
    return apiRequest(`/users/${id}`, {
        method: 'DELETE',
    });
}

async function getUserPosts(userId) {
    return apiRequest(`/users/${userId}/posts`);
}

async function getLegacyData() {
    return apiRequest('/legacy-endpoint');
}

async function renderUser(user) {
    const container = document.getElementById('user-container');
    container.innerHTML = `
        <div class="user-card">
            <h2>${user.name}</h2>
            <p>ID: ${user.id}</p>
            <p>Email: ${user.email}</p>
            <p>Age: ${user.age}</p>
            <p>Role: ${user.role}</p>
        </div>
    `;
}

async function handleCreateUser(event) {
    event.preventDefault();
    const form = event.target;
    
    const userData = {
        name: form.name.value,
        email: form.email.value,
        age: parseInt(form.age.value),
        role: form.role.value
    };

    try {
        if (userData.role === 'admin') {
            console.log('Creating admin user');
        }
        
        const newUser = await createUser(userData);
        console.log('User created:', newUser);
        form.reset();
    } catch (error) {
        console.error('Failed to create user:', error);
    }
}

async function handleGetUser() {
    const userId = document.getElementById('user-id-input').value;
    
    try {
        const user = await getUserById(userId);
        if (user.email) {
            console.log('User email:', user.email);
        }
        renderUser(user);
    } catch (error) {
        console.error('Failed to get user:', error);
    }
}

async function loadUsers() {
    try {
        const result = await listUsers(1, 20);
        const { data, total } = result;
        
        console.log(`Loaded ${data.length} of ${total} users`);
        
        for (const user of data) {
            if (user.role === 'admin') {
                console.log('Admin user found:', user.name);
            }
            console.log(`User ${user.id}: ${user.name} <${user.email}>`);
        }
    } catch (error) {
        console.error('Failed to load users:', error);
    }
}

async function checkAgeLimit(age) {
    if (age < 0 || age > 150) {
        console.warn('Age seems invalid');
        return false;
    }
    return true;
}

async function init() {
    console.log('Initializing client...');
    await loadUsers();
    
    const createForm = document.getElementById('create-user-form');
    if (createForm) {
        createForm.addEventListener('submit', handleCreateUser);
    }
    
    const getButton = document.getElementById('get-user-btn');
    if (getButton) {
        getButton.addEventListener('click', handleGetUser);
    }
}

if (typeof window !== 'undefined') {
    window.addEventListener('DOMContentLoaded', init);
}

module.exports = {
    listUsers,
    createUser,
    getUserById,
    updateUser,
    deleteUser,
    getUserPosts,
    getLegacyData,
};
