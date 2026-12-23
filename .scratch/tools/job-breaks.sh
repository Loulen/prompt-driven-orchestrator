# job-breaks.sh <crate>+<name> : the breaks of bugs/breaks-<name>.json, one at a time, on the tests as they are, then on the tests before the second reading (bugs/breaks-<name>.patch undone)
C=${1%+*}; N=${1#*+}; P=$PWD; T=$HOME/.cache/acogni-perf/tests; F=$(cat $T/bugs/breaks-$N.filter)
echo "== with the added checks"; python3 $T/tools/rustbugs.py $T/bugs/breaks-$N.json crates/$C $P -E "$F"
mkdir -p $HOME/before; rsync -a --exclude target --exclude node_modules --exclude .git --exclude out $P/ $HOME/before/
(cd $HOME/before && patch -R -p1 -s < $T/bugs/breaks-$N.patch) || exit 1
echo "== before them"; python3 $T/tools/rustbugs.py $T/bugs/breaks-$N.json crates/$C $HOME/before -E "$F"
