// Optional macOS benchmark reader. The Python parent retains its exited
// child with WNOWAIT and passes its PID before wait4. Never linked to the app.
#include <inttypes.h>
#include <libproc.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    char *end;
    const long pid = strtol(argv[1], &end, 10);
    if (end == argv[1] || *end || pid <= 0 || pid > INT32_MAX) return 2;
    struct rusage_info_v6 ru = {0};
    if (proc_pid_rusage((pid_t)pid, RUSAGE_INFO_V6, (rusage_info_t *)&ru) != 0) {
        perror("proc_pid_rusage");
        return 1;
    }
    printf("%" PRIu64 " %" PRIu64 " %" PRIu64 " %" PRIu64 " %" PRIu64 "\n",
           ru.ri_energy_nj, ru.ri_penergy_nj, ru.ri_cycles, ru.ri_instructions,
           ru.ri_lifetime_max_phys_footprint);
    return 0;
}
