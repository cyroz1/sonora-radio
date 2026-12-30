#include "backend/mpris.h"
#include <cassert>
int main(){
 radio::Mpris bus;
 auto players=bus.players();
 assert(players.size()==1 && players.front()=="org.mpris.MediaPlayer2.sonora");
 assert(bus.pid(bus.owner(players.front()))>0);
}
