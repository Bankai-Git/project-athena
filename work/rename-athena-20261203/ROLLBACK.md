Rollback (from root TTY, no athena session): usermod -l thanawut -d /home/thanawut -m athena; groupmod -n thanawut athena;
sed -i 's/^athena:/thanawut:/' /etc/subuid /etc/subgid; rm /home/thanawut (symlink) BEFORE usermod -m; hostnamectl set-hostname thanawut-ProLiant-DL360-Gen9;
restore /etc/hosts, polkit rule and AccountsService from /var/backups/noras-rename-20261203/; sudo tailscale set --hostname=thanawut-proliant-dl360-gen9.
